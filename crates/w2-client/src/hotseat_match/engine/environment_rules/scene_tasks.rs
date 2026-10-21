//! The two nonphysical children produced by45c120. They share the normal
//! MatchCore RNG/base-event owner under address5; neither owns a private clock.

use w2_sim::{
    fixed_word::fixed_mul,
    random::{GameRandomStream, GameRandomStreams},
    terrain::MonoMask,
};

pub(in crate::hotseat_match) const MAX_SCENE_TASKS: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum SceneTaskKind {
    BelowWater,
    AboveWater,
    MovingText {
        text: [u8; 16],
        selector: u8,
        rank: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SceneTask {
    pub order: u64,
    pub kind: SceneTaskKind,
    ///78/7c/80/84/88/8c/90: position, velocity, force multiplier, phase, resource.
    pub words: [i32; 7],
}

impl SceneTask {
    fn new(order: u64, waterline: i32, packet: [i32; 5]) -> Self {
        let [x, y, vx, vy, kind] = packet;
        Self {
            order,
            kind: if waterline > y >> 16 {
                SceneTaskKind::AboveWater
            } else {
                SceneTaskKind::BelowWater
            },
            words: [
                x,
                y,
                vx,
                vy,
                kind.wrapping_mul(0x9999).wrapping_add(0x6667),
                0,
                kind.wrapping_add(0x299),
            ],
        }
    }

    ///404f50/4594803eb. Same tag4 mode0 writer/queue as ordinary sprites.
    pub fn draw_packet(self) -> [u32; 9] {
        [
            4,
            0x120000,
            0,
            self.words[0] as u32 & 0xffff_0000,
            self.words[1] as u32 & 0xffff_0000,
            0,
            0,
            self.words[6] as u32,
            self.words[5] as u32,
        ]
    }

    fn base_visit(
        &mut self,
        random: &mut GameRandomStreams,
        force_y: i32,
        waterline: i32,
        _terrain: MonoMask<'_>,
    ) -> bool {
        let words = &mut self.words;
        words[0] = words[0].wrapping_add(words[2]);
        words[1] = words[1].wrapping_add(words[3]);
        words[3] = words[3].wrapping_sub(fixed_mul(force_y, words[4]));
        words[2] = words[2]
            .wrapping_add((random.next_u32(GameRandomStream::State30c8) & 0xffff) as i32 - 0x8000);
        words[3] = words[3]
            .wrapping_add((random.next_u32(GameRandomStream::State30c8) & 0xffff) as i32 - 0x8000);
        words[2] = fixed_mul(words[2], 0xcccc);
        words[3] = fixed_mul(words[3], 0xcccc);
        let retained = match self.kind {
            SceneTaskKind::BelowWater | SceneTaskKind::MovingText { .. } => {
                waterline < words[1] >> 16
            }
            //459593 calls4175b0 (XOR EAX,EAX; RET8); its zero result
            //takes45959a straight to destruction.417590 is unreachable.
            SceneTaskKind::AboveWater => false,
        };
        if retained && !matches!(self.kind, SceneTaskKind::MovingText { .. }) {
            words[5] = words[5].wrapping_add(0x189);
        }
        retained
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SceneTasks {
    pub slots: [Option<SceneTask>; MAX_SCENE_TASKS],
    pub next_order: u64,
}

impl Default for SceneTasks {
    fn default() -> Self {
        Self {
            slots: [None; MAX_SCENE_TASKS],
            next_order: 0,
        }
    }
}

impl SceneTasks {
    pub(in crate::hotseat_match) const CAPACITY: usize = MAX_SCENE_TASKS;

    ///Immediate45c120 admission at the actual producer visit. No base event,
    ///child movement, random draw or phase advancement occurs here. The caller
    ///has already consumed its own113c draw before any shared96-slot refusal.
    pub fn emit(&mut self, packet: [i32; 5], waterline: i32) -> Result<(), String> {
        if !(1..=4).contains(&packet[4]) {
            return Err("Unsupported normal scene emission kind.".to_owned());
        }
        if let Some(slot) = self.slots.iter().position(Option::is_none) {
            let next = self
                .next_order
                .checked_add(1)
                .ok_or("Scene child order exhausted.")?;
            self.slots[slot] = Some(SceneTask::new(self.next_order, waterline, packet));
            self.next_order = next;
        }
        Ok(())
    }

    ///The real45c120 constructor receipt joins Spark/debris address5 order.
    ///No physical registry ID is allocated. Rejection retains this whole pool.
    pub(in crate::hotseat_match::engine) fn emit_recorded(
        &mut self,
        packet: [i32; 5],
        waterline: i32,
        journal: &mut super::super::request_journal::MatchRequestJournal,
    ) -> Result<(), String> {
        let available = self.slots.iter().position(Option::is_none);
        let order = self.next_order;
        let mut staged = *self;
        staged.emit(packet, waterline)?;
        if let Some(slot) = available {
            journal.scene_insert(slot as u16, order)?;
        }
        *self = staged;
        Ok(())
    }

    ///41d8bb ->45c080 copies the pending-damage decimal before removing
    ///the worm. This retained child shares the exact address5 admission pool.
    pub(in crate::hotseat_match::engine) fn emit_removed_damage(
        &mut self,
        position: [i32; 2],
        pending: i32,
        raw_team: u32,
        rank: u32,
        journal: &mut super::super::request_journal::MatchRequestJournal,
    ) -> Result<(), String> {
        if pending == 0 {
            return Ok(());
        }
        let selector = raw_team
            .checked_add(8)
            .filter(|selector| (9..=14).contains(selector))
            .ok_or("The removed damage text has no checked team font.")?
            as u8;
        let decimal = pending.to_string();
        let mut text = [0; 16];
        text[..decimal.len()].copy_from_slice(decimal.as_bytes());
        if let Some(slot) = self.slots.iter().position(Option::is_none) {
            let next = self
                .next_order
                .checked_add(1)
                .ok_or("Scene child order exhausted.")?;
            journal.scene_insert(slot as u16, self.next_order)?;
            self.slots[slot] = Some(SceneTask {
                order: self.next_order,
                kind: SceneTaskKind::MovingText {
                    text,
                    selector,
                    rank,
                },
                words: [position[0], position[1], 0, 0, 0x13333, 0, 0],
            });
            self.next_order = next;
        }
        Ok(())
    }

    ///Only the actual address5 broadcaster chooses a child's visit position.
    pub fn visit_child(
        &mut self,
        identity: (u16, u64),
        random: &mut GameRandomStreams,
        force_y: i32,
        waterline: i32,
        terrain: MonoMask<'_>,
    ) -> Result<bool, String> {
        let (slot, order) = identity;
        let child = self
            .slots
            .get_mut(usize::from(slot))
            .and_then(Option::as_mut)
            .filter(|child| child.order == order)
            .ok_or("The address5 scene child identity is absent or reused.")?;
        let retained = child.base_visit(random, force_y, waterline, terrain);
        if !retained {
            self.slots[usize::from(slot)] = None;
        }
        Ok(retained)
    }
}
