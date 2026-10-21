//! The real4151a0 consumer over the enclosing staged match transaction.
//! No IO, copied RNG, replacement inventory or independent physical visit.
use super::super::{MatchControls, MatchProjectile, request_journal::MatchRequestJournal};
use super::{WorldObjectState, WorldRegistryState};
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use crate::hotseat_match::{CheckedHotseatSetup, controls::inventory};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::MAX_TEAMS;
use w2_sim::{
    ground_step::GroundPosition,
    random::GameRandomStream,
    world_objects::{
        CrateContents, CratePickupCandidate, CratePickupHost, CratePickupNotice,
        CratePickupOutcome, collect_crate,
    },
    worm_movement::{MovementMatchServices, MovementRequest},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct WorldIdentity {
    pub slot: usize,
    pub order: u64,
}

/// Typed committed notification; original formatted strings/art stay external.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldPickupNotice {
    pub collector: [u32; 2],
    pub contents: CratePickupNotice,
}

struct Pickup<'a, 'session> {
    services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    configuration: &'a CheckedHotseatSetup,
    controls: &'a mut MatchControls,
    entries: &'a mut ProjectilePool,
    flags: &'a mut [u32; MAX_TEAMS],
    live_crates: &'a mut i32,
    journal: &'a mut MatchRequestJournal,
    notices: &'a mut Vec<WorldPickupNotice>,
    collector: [u32; 2],
    position: GroundPosition,
    source: Option<WorldIdentity>,
    cursor: Option<(u64, usize)>,
}

impl Pickup<'_, '_> {
    fn next(&mut self) -> Option<CratePickupCandidate<WorldIdentity>> {
        let (order, slot, entry) = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(slot, entry)| entry.as_ref().map(|entry| (entry.order, slot, entry)))
            .filter(|(order, slot, entry)| {
                !entry.body.removed
                    && self
                        .cursor
                        .is_none_or(|previous| (*order, *slot) > previous)
            })
            .min_by_key(|(order, slot, _)| (*order, *slot))?;
        self.cursor = Some((order, slot));
        let identity = WorldIdentity { slot, order };
        Some(CratePickupCandidate {
            identity,
            category: entry.world.map_or(20, |world| u32::from(world.category())),
            is_collector: self.source == Some(identity),
            position: entry.body.position,
        })
    }

    fn entry_mut(&mut self, identity: WorldIdentity) -> Result<&mut MatchProjectile, String> {
        self.entries
            .get_mut(identity.slot)
            .and_then(Option::as_mut)
            .filter(|entry| entry.order == identity.order && !entry.body.removed)
            .ok_or_else(|| "The collected crate appearance is no longer registered.".into())
    }

    fn actor_slot(&self, team: u32, worm: u32) -> Result<usize, String> {
        if !team.checked_sub(1).is_some_and(|team| {
            self.configuration
                .roster
                .counts
                .get(team as usize)
                .is_some_and(|count| *count != 0)
        }) || !(1..=8).contains(&worm)
        {
            return Err("The crate collector has no admitted roster identity.".into());
        }
        let slot = ((team - 1) * 8 + worm - 1) as usize;
        self.services.actor(slot).string_err()?;
        Ok(slot)
    }

    fn stock_cell(&self, team: u32, physical: i32) -> Result<(usize, usize), String> {
        let team = team
            .checked_sub(1)
            .filter(|team| {
                self.configuration
                    .roster
                    .counts
                    .get(*team as usize)
                    .is_some_and(|count| *count != 0)
            })
            .ok_or("The crate grant has no admitted team.")? as usize;
        let id = GameWeaponId::new(physical as u32).string_err()?;
        let index = self
            .configuration
            .weapons
            .iter()
            .position(|weapon| weapon.id == id)
            .ok_or_else(|| format!("Crate weapon {physical} was not prepared before Start."))?;
        Ok((index, team))
    }
}

impl CratePickupHost for Pickup<'_, '_> {
    type Error = String;
    type Identity = WorldIdentity;
    fn collector_position(&self) -> GroundPosition {
        self.position
    }
    //Captured415780 is exactly RET8: no roster write or RNG.
    fn observe_collector(&mut self, _: u32, _: u32) -> Result<(), String> {
        Ok(())
    }
    fn first_object(&mut self) -> Result<Option<CratePickupCandidate<WorldIdentity>>, String> {
        self.cursor = None;
        Ok(self.next())
    }
    fn next_object(&mut self) -> Result<Option<CratePickupCandidate<WorldIdentity>>, String> {
        Ok(self.next())
    }
    fn query_contents(&mut self, identity: WorldIdentity) -> Result<Option<CrateContents>, String> {
        // Crate virtual0C is459210. For7d8 it copies144..150 and returns1
        // without inspecting mode8c,134, or the requested buffer size.
        // Membership/liveness belongs to entry_mut and the ordered registry.
        Ok(match self.entry_mut(identity)?.world {
            Some(WorldObjectState::Crate(state)) => Some(state.contents),
            _ => None,
        })
    }
    fn health(&mut self, team: u32, worm: u32) -> Result<i32, String> {
        self.services
            .actor(self.actor_slot(team, worm)?)
            .string_err()?
            .health()
            .map(|health| health.current)
            .ok_or("The collector has no health binding.".into())
    }
    fn set_health(&mut self, team: u32, worm: u32, value: i32) -> Result<(), String> {
        let slot = self.actor_slot(team, worm)?;
        let mut health = self
            .services
            .actor(slot)
            .string_err()?
            .health()
            .copied()
            .ok_or("The collector has no health binding.")?;
        health.current = value.min(9999);
        self.services.set_health(slot, health).string_err()
    }
    fn draw_1138(&mut self) -> Result<u32, String> {
        self.services
            .with_random(|random| Ok(random.next_u32(GameRandomStream::State1138)))
    }
    fn stock(&mut self, team: u32, physical: i32) -> Result<i32, String> {
        let (index, team) = self.stock_cell(team, physical)?;
        Ok(self.controls.ammunition[index][team])
    }
    fn add_stock(&mut self, team: u32, physical: i32, quantity: u32) -> Result<(), String> {
        let (index, team) = self.stock_cell(team, physical)?;
        inventory::adjust(&mut self.controls.ammunition[index][team], quantity as i32);
        Ok(())
    }
    fn team_flags(&mut self, team: u32) -> Result<u32, String> {
        self.flags
            .get(team.wrapping_sub(1) as usize)
            .copied()
            .ok_or("The sentinel has no admitted team.".into())
    }
    fn set_team_flags(&mut self, team: u32, flags: u32) -> Result<(), String> {
        *self
            .flags
            .get_mut(team.wrapping_sub(1) as usize)
            .ok_or("The sentinel has no admitted team.")? = flags;
        Ok(())
    }
    fn notify(&mut self, team: u32, contents: CratePickupNotice) -> Result<(), String> {
        if team != self.collector[0] {
            return Err("The committed crate notice identity is invalid.".into());
        }
        if self.notices.len() < super::super::request_journal::MAX_PRESENTATION_RECEIPTS {
            self.notices.push(WorldPickupNotice {
                collector: self.collector,
                contents,
            });
        }
        Ok(())
    }
    fn pickup_cue(&mut self, team: u32) -> Result<(), String> {
        let slot = self.actor_slot(team, self.collector[1])?;
        self.journal.flush(self.services).string_err()?;
        //45bec0 maps team/ordinal7 to the selected speech bank. Cached
        //44ea00 registers that ordinal as Collect.wav; no RNG is consumed.
        self.journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 9,
                    words: [team, 7, 1],
                },
            )
            .string_err()
    }
    fn booby_event_432(&mut self, identity: WorldIdentity) -> Result<(), String> {
        let entry = self.entry_mut(identity)?;
        let Some(WorldObjectState::Crate(mut state)) = entry.world else {
            return Err("The booby event has no retained crate receiver.".into());
        };
        state.enter_mode(&mut entry.body, 0x67);
        entry.world = Some(WorldObjectState::Crate(state));
        Ok(())
    }
    fn queue_collected_3ef(&mut self) -> Result<(), String> {
        let slot = self.actor_slot(self.collector[0], self.collector[1])?;
        self.journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x3ef,
                    words: [0; 3],
                },
            )
            .string_err()
    }
    fn remove(&mut self, identity: WorldIdentity) -> Result<(), String> {
        let rank = self.entry_mut(identity)?.physical_rank;
        self.journal
            .remove_projectile(identity.slot, identity.order)?;
        self.entries[identity.slot] = None;
        for entry in self.entries.iter_mut().flatten() {
            if entry.physical_rank > rank {
                entry.physical_rank = entry.physical_rank.wrapping_sub(1);
            }
        }
        *self.live_crates = self.live_crates.wrapping_sub(1);
        Ok(())
    }
}

///Invoked at the proved41d6f1 /437cc0 virtual4C boundary. The caller's range
///is32pixels in signed16.16, strict on both axes, not Euclidean distance.
#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn collect_at(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    configuration: &CheckedHotseatSetup,
    controls: &mut MatchControls,
    entries: &mut ProjectilePool,
    registry: &mut WorldRegistryState,
    journal: &mut MatchRequestJournal,
    notices: &mut Vec<WorldPickupNotice>,
    collector: [u32; 2],
    position: GroundPosition,
    source: Option<WorldIdentity>,
    health_amount: u8,
) -> Result<CratePickupOutcome<WorldIdentity>, String> {
    let WorldRegistryState {
        live_crates,
        booby,
        team_flags: flags,
        ..
    } = registry;
    let mut host = Pickup {
        services,
        configuration,
        controls,
        entries,
        flags,
        live_crates,
        journal,
        notices,
        collector,
        position,
        source,
        cursor: None,
    };
    collect_crate(
        &mut host,
        booby,
        collector[0],
        collector[1],
        0x200000,
        health_amount,
    )
    .map_err(|error| format!("Automatic crate collection failed: {error:?}"))
}

///41d6d2..41d716: exactly one virtual4C call between the existing actor head
///prefix and water/death/principal. A positive result increments415fc0 by1.
#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn actor_pickup(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    configuration: &CheckedHotseatSetup,
    controls: &mut MatchControls,
    entries: &mut ProjectilePool,
    state: &mut super::WorldMatchState,
    journal: &mut MatchRequestJournal,
    notices: &mut Vec<WorldPickupNotice>,
    slot: usize,
) -> Result<(), String> {
    let actor = services.actor(slot).string_err()?;
    if actor.words().control.word_14c != 0 {
        let position = actor.words().body.contact.landing.position;
        let collector = [(slot / 8 + 1) as u32, (slot % 8 + 1) as u32];
        let result = collect_at(
            services,
            configuration,
            controls,
            entries,
            &mut state.registry,
            journal,
            notices,
            collector,
            position,
            None,
            state.options.drop.health_difference,
        )?;
        if matches!(result, CratePickupOutcome::Collected(_)) {
            state.registry.collected[slot] = state.registry.collected[slot].wrapping_add(1);
        }
    }
    let actor = services.actor(slot).string_err()?;
    let entry = actor.words().body.contact.landing.entry;
    if (actor.words().control.word_13c == 0 && entry.word_8c == 0x65)
        || actor.health().is_some_and(|health| health.pending != 0)
    {
        services.set_match_pickup_gate(slot, 0).string_err()?;
    }
    Ok(())
}

///437cc0's mode4 owner-qualified call uses the animal's current body position;
///it never consults the active human owner or resets that actor's14c gate.
pub(in crate::hotseat_match::engine) fn animal_pickup(
    ctx: &mut super::super::animal_host::NormalAnimalContext<'_, '_, '_>,
    state: &mut super::WorldMatchState,
    notices: &mut Vec<WorldPickupNotice>,
) -> Result<i32, String> {
    let collector = [ctx.packet[0], ctx.packet[1]];
    if collector[0] == 0 {
        return Ok(0);
    }
    let outcome = collect_at(
        ctx.services,
        ctx.configuration,
        ctx.controls,
        ctx.projectiles,
        &mut state.registry,
        ctx.journal,
        notices,
        collector,
        ctx.body.position,
        Some(WorldIdentity {
            slot: ctx.registry_slot,
            order: ctx.order,
        }),
        state.options.drop.health_difference,
    )?;
    Ok(match outcome {
        CratePickupOutcome::None => 0,
        CratePickupOutcome::BoobyTrapped(_) => -1,
        CratePickupOutcome::Collected(_) => {
            let slot = ((collector[0] - 1) * 8 + collector[1] - 1) as usize;
            state.registry.collected[slot] = state.registry.collected[slot].wrapping_add(1);
            1
        }
    })
}
