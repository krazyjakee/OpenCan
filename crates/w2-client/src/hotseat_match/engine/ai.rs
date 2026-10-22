//! Original CPU task consumer inside the existing MatchCore transaction.
//! This owner retains decision history only. The staged movement session,
//! controls, physical registry and journal remain authoritative for all work.
mod evaluate;

pub(super) mod world;

use super::*;
use crate::StringErr;
use w2_sim::ai::{CpuPacket, CpuTask, CpuTaskOutput, CpuTeamMemory};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CpuMatchState {
    pub teams: [CpuTeamMemory; 6],
    pub active_team: Option<u8>,
    pub task: Option<Box<CpuTask>>,
    pub last_output: Option<CpuTaskOutput>,
    pub last_packets: Vec<CpuPacket>,
    pub undefined_direct_aim: bool,
}

impl CpuMatchState {
    pub fn canonical_words(&self) -> Vec<u32> {
        let mut words = Vec::new();
        for team in self.teams {
            words.extend([team.secondary as u32, u32::from(team.no_begin_fire)]);
        }
        words.extend([
            self.active_team.map_or(0, u32::from),
            u32::from(self.undefined_direct_aim),
            u32::from(self.task.is_some()),
        ]);
        if let Some(task) = self.task.as_ref() {
            task.canonical_words(&mut |word| words.push(word));
        }
        words.push(u32::from(self.last_output.is_some()));
        if let Some(out) = self.last_output {
            words.extend([
                u32::from(out.thinking),
                u32::from(out.retired),
                u32::from(out.alignment.is_some()),
            ]);
            if let Some([x, y]) = out.alignment {
                words.extend([x as u32, y as u32]);
            }
            words.push(u32::from(out.action.is_some()));
            if let Some(action) = out.action {
                words.extend([
                    action.code as u32,
                    action.physical,
                    action.fuse_seconds as u32,
                    action.target_pixels[0] as u32,
                    action.target_pixels[1] as u32,
                    action.target_word,
                ]);
            }
        }
        words.push(self.last_packets.len() as u32);
        for packet in &self.last_packets {
            words.extend([packet.tag, u32::from(packet.len)]);
            words.extend(packet.words);
        }
        words
    }

    ///Only TEAM413 calls this, after407420 and before438d30 wind. An
    ///actor-only manual413 keeps the task and its local stream intact.
    pub fn begin_team(
        &mut self,
        configuration: &CheckedHotseatSetup,
        team: u8,
        shared_1138: u32,
        living_worms: u8,
    ) -> Result<(), String> {
        self.finish_team(configuration)?;
        let Some(cpu) = configuration.cpu.as_ref() else {
            return Ok(());
        };
        let index = usize::from(team.checked_sub(1).ok_or("CPU team identity is zero.")?);
        let byte = *cpu
            .team_bytes
            .get(index)
            .ok_or("CPU team is outside the checked roster.")?;
        let Some(profile) = self.teams[index].begin_turn(byte) else {
            return Ok(());
        };
        self.active_team = Some(team);
        self.task = Some(Box::new(CpuTask::new(profile, shared_1138, living_worms)));
        self.last_output = None;
        self.last_packets.clear();
        self.undefined_direct_aim = false;
        Ok(())
    }

    pub fn finish_team(&mut self, configuration: &CheckedHotseatSetup) -> Result<(), String> {
        let Some(team) = self.active_team.take() else {
            return Ok(());
        };
        let index = usize::from(team - 1);
        let byte = configuration
            .cpu
            .as_ref()
            .and_then(|cpu| cpu.team_bytes.get(index))
            .copied()
            .ok_or("The CPU task lost its checked team profile.")?;
        self.teams[index].finish_turn(byte);
        self.task = None;
        Ok(())
    }

    ///Observe the actual admitted TEAM407 prefix, including a later rejected
    ///weapon principal. This is not an ammunition-spent or hit notification.
    pub fn begin_fire(&mut self, slot: usize) {
        if self.active_team == Some((slot / 8 + 1) as u8) {
            self.teams[slot / 8].begin_fire();
        }
    }

    pub fn reconcile_owner(
        &mut self,
        configuration: &CheckedHotseatSetup,
        controls: &MatchControls,
    ) -> Result<(), String> {
        if let Some(team) = self.active_team
            && controls.inventory_active_worms[usize::from(team - 1)] == 0
        {
            self.finish_team(configuration)?;
        }
        Ok(())
    }

    ///Produce ordered inputs against the actual previous committed world,
    ///before its next accepted work. A failed enclosing tick discards this
    ///entire staged state, generated inputs, alignment and shared RNG draws.
    pub fn produce(
        &mut self,
        frame: &mut world::World<'_, '_>,
    ) -> Result<Vec<MatchCommand>, String> {
        self.last_output = None;
        self.last_packets.clear();
        let Some(team) = self.active_team else {
            return Ok(Vec::new());
        };
        let Some(task) = self.task.as_mut() else {
            return Err("An active CPU team has no retained task.".into());
        };
        let output = task
            .visit(frame)
            .map_err(|error| format!("Original CPU work is unavailable: {error:?}"))?;
        frame.check_query()?;
        self.undefined_direct_aim |= frame.undefined_direct_aim.get();
        let mut commands = Vec::new();
        if let Some(alignment) = output.alignment {
            let position = GroundPosition::new(alignment[0], alignment[1]);
            if super::constraint_host::position_blocked(
                frame.services,
                frame.resources,
                frame.configuration,
                frame.entries,
                frame.graves,
                frame.resources.terrain.mask().rows(),
                frame.slot,
                position,
            )? {
                return Err("The CPU's checked FC alignment changed before its commit.".into());
            }
            frame
                .services
                .commit_registry_position(frame.slot, position)
                .string_err()?;
        }
        if let Some(action) = output.action {
            let worm = (frame.slot % 8 + 1) as u32;
            for &packet in action.packets(u32::from(team), worm).as_slice() {
                self.last_packets.push(packet);
                translate(packet, frame.slot, frame.configuration, &mut commands)?;
            }
        }
        self.last_output = Some(output);
        Ok(commands)
    }
}

///The original CPU sends41e straight to the team. Human439c80's menu-mode
///and4b4 checks do not precede this producer. The SAME next-living loop and
///existing416/413/407420 transaction still perform the resulting switch.
pub(super) fn cycle_candidate(
    controls: &MatchControls,
    turn: &TurnState,
    services: &w2_sim::worm_movement::MovementMatchServices<'_, 48>,
    configuration: &CheckedHotseatSetup,
) -> Result<Option<usize>, MovementSessionError> {
    let Some((team, current)) = turn.active else {
        return Ok(None);
    };
    //407500 refuses the switch outside Active/Retreat (select_cpu_worm);
    //a late41e after the turn resolves is a no-op, not a broken owner.
    if !matches!(
        turn.phase,
        w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat
    ) {
        return Ok(None);
    }
    let index = usize::from(team - 1);
    if controls.inventory_active_worms[index] != u32::from(current) {
        return Ok(None);
    }
    let next = super::super::controls::inventory::manual_selection::next_worm(
        current,
        configuration.roster.counts[index],
        |worm| {
            services.actors()[index * 8 + usize::from(worm - 1)]
                .as_ref()
                .and_then(|actor| actor.health())
                .map_or(0, |health| health.current)
        },
    )?;
    Ok(next.map(|worm| index * 8 + usize::from(worm - 1)))
}

fn translate(
    packet: CpuPacket,
    slot: usize,
    configuration: &CheckedHotseatSetup,
    commands: &mut Vec<MatchCommand>,
) -> Result<(), String> {
    let mut actions = Vec::new();
    let mut push = |action| actions.push(action);
    match packet.tag {
        0x3ff | 0x400 | 0x403..=0x406 => push(MatchAction::Movement(packet.tag)),
        0x401 => push(MatchAction::Aim {
            up: true,
            down: false,
        }),
        0x402 => push(MatchAction::Aim {
            up: false,
            down: true,
        }),
        0x407 => push(MatchAction::BeginCharge),
        0x408 => push(MatchAction::ReleaseFire),
        0x409 => push(MatchAction::Skip),
        0x40e => push(MatchAction::SetFuse(
            u8::try_from(packet.words[2])
                .map_err(|_| "CPU fuse word is outside its original0..4 producer.")?,
        )),
        0x411 => {
            //4577f0 emits one original receiver packet, not two modern human
            //gestures. Preserve its identity and raw signed direction word.
            if packet.len != 5 || packet.words[4] != 0 {
                return Err("The CPU target packet has unrecovered trailing words.".into());
            }
            push(MatchAction::CpuTarget(packet.words));
        }
        0x412 => {
            let index = configuration
                .weapons
                .iter()
                .position(|weapon| weapon.id.value() == packet.words[2])
                .ok_or("The CPU selected an unprepared physical capability.")?;
            push(MatchAction::SelectWeapon(index));
        }
        0x41e => push(MatchAction::CycleWorm),
        _ => return Err("The CPU output has no recovered command receiver.".into()),
    }
    commands.extend(actions.into_iter().map(|action| MatchCommand {
        actor_slot: slot,
        action,
    }));
    Ok(())
}
