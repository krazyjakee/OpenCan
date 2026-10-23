//! Retained426430/4269d0 root HUD state in the SAME transactional MatchCore.
//! This is not CaptionLog, a config-derived row snapshot, or native HUD pixels.
//! The parent supplies genuine ordered42d and row producer events and places
//! the two3ea visits around the same intervening water/environment receivers.

use crate::hotseat_match::controls::actor_draw::ActorStatus;
use w2_sim::hotseat_match::MAX_TEAMS;

const CAPTION_SLOTS: usize = 8;
const CAPTION_BYTES: usize = 80;
const ONE: i32 = 0x10000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct Caption {
    pub(in crate::hotseat_match) selector: u32,
    ///The native0x50-byte bounded copy plus its explicit trailing NUL.
    pub(in crate::hotseat_match) text: [u8; CAPTION_BYTES + 1],
    ///Frozen41a540 operands, formatted only for the permitted local view.
    ///Text captions never carry this payload; no private formatted stock leaks.
    pub(in crate::hotseat_match) actor_status: Option<(u32, ActorStatus)>,
    ///4151a0 posts a weapon or special crate's text only where45bd70 shows
    ///that team's stock. Every peer keeps the caption; each view gates it.
    pub(in crate::hotseat_match) private_to: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CaptionRing {
    slots: [Option<Caption>; CAPTION_SLOTS],
    write_124: usize,
    read_128: usize,
    phase_12c: u32,
    elapsed_130: i32,
    fraction_134: i32,
}

impl Default for CaptionRing {
    fn default() -> Self {
        //4269d0 explicitly initializes all five cursor/phase words to0.
        Self {
            slots: std::array::from_fn(|_| None),
            write_124: 0,
            read_128: 0,
            phase_12c: 0,
            elapsed_130: 0,
            fraction_134: 0,
        }
    }
}

impl CaptionRing {
    fn depth(&self) -> usize {
        (self.write_124 + CAPTION_SLOTS - self.read_128) % CAPTION_SLOTS
    }

    fn enqueue_42d(&mut self, selector: u32, text: &[u8]) -> bool {
        self.enqueue_private_42d(selector, text, None)
    }

    fn enqueue_private_42d(
        &mut self,
        selector: u32,
        mut text: &[u8],
        private_to: Option<u32>,
    ) -> bool {
        let flush = text.first() == Some(&b'!');
        if flush {
            text = &text[1..];
        }
        let mut copied = [0; CAPTION_BYTES + 1];
        for (output, &byte) in copied[..CAPTION_BYTES].iter_mut().zip(text) {
            if byte == 0 {
                break;
            }
            *output = byte;
        }
        self.enqueue(
            Caption {
                selector,
                text: copied,
                actor_status: None,
                private_to,
            },
            flush,
        )
    }

    fn enqueue(&mut self, caption: Caption, flush: bool) -> bool {
        if flush {
            self.phase_12c = 0;
            self.write_124 = self.read_128;
        }
        let next = (self.write_124 + 1) % CAPTION_SLOTS;
        if next == self.read_128 {
            return false;
        }
        self.slots[self.write_124] = Some(caption);
        self.write_124 = next;
        true
    }

    fn visit_428410(&mut self) {
        let depth = self.depth();
        if depth == 0 {
            return;
        }
        let hold = match depth {
            1 => 2000,
            2 => 1500,
            _ => 1000,
        };
        //Each native branch returns: no same-visit phase fallthrough.
        match self.phase_12c {
            0 => {
                self.phase_12c = 1;
                self.fraction_134 = 0;
            }
            1 => {
                self.fraction_134 = self.fraction_134.wrapping_add(0x11eb);
                if self.fraction_134 >= ONE {
                    self.phase_12c = 2;
                    self.fraction_134 = ONE;
                    self.elapsed_130 = 0;
                }
            }
            2 => {
                self.elapsed_130 = self.elapsed_130.wrapping_add(20);
                if self.elapsed_130 > hold {
                    self.phase_12c = 3;
                }
            }
            3 => {
                self.fraction_134 = self.fraction_134.wrapping_sub(0x11eb);
                if self.fraction_134 <= 0 {
                    self.phase_12c = 0;
                    self.read_128 = (self.read_128 + 1) % CAPTION_SLOTS;
                }
            }
            _ => {}
        }
    }
}

///The actual row-animation producer words. These are not inferred from
///health snapshots or turn outcomes. The missing producer binding must supply
///them at its real call site, before4279f0 consumes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct RowProducerWords {
    pub(in crate::hotseat_match) swap_phase_98: i32,
    pub(in crate::hotseat_match) swap_row_9c: i32,
    pub(in crate::hotseat_match) position_a0: i32,
    pub(in crate::hotseat_match) velocity_a4: i32,
    pub(in crate::hotseat_match) remove_row_a8: i32,
    pub(in crate::hotseat_match) removal_phase_ac: i32,
}

impl Default for RowProducerWords {
    fn default() -> Self {
        //426430 at42647e..42649f, not an assumed inactive profile.
        Self {
            swap_phase_98: 0,
            swap_row_9c: -1,
            position_a0: 0,
            velocity_a4: 0,
            remove_row_a8: 0,
            removal_phase_ac: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::hotseat_match) struct RowEffects {
    pub(in crate::hotseat_match) swapped: Option<[usize; 2]>,
    pub(in crate::hotseat_match) removed: Option<usize>,
    ///Exact45c000 cue86 amplitude argument. Reporting it is not playback.
    pub(in crate::hotseat_match) bounce_amplitude: Option<i32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::hotseat_match) struct BarWords {
    pub(in crate::hotseat_match) current_b0: i32,
    pub(in crate::hotseat_match) target_b4: i32,
    pub(in crate::hotseat_match) hold_b8: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct RootHud {
    caption: CaptionRing,
    rows: Vec<u32>,
    row_words: RowProducerWords,
    bars: BarWords,
}

impl RootHud {
    pub(in crate::hotseat_match) fn new(registered_count: usize) -> Result<Self, String> {
        if registered_count > MAX_TEAMS {
            return Err(
                "Root HUD registration exceeds the actual physical team domain.".to_owned(),
            );
        }
        //426430 initializes actual108 rows with IDs1..N. Later visits mutate
        //ONLY IDs on swaps/removal; neither health fractions nor config order
        //may overwrite these retained identities.
        Ok(Self {
            caption: CaptionRing::default(),
            rows: (1..=registered_count as u32).collect(),
            row_words: RowProducerWords::default(),
            bars: BarWords::default(),
        })
    }

    ///Typed retained words, including queued source bytes and cursor state.
    ///No native padding/uninitialized slots or presentation texture enters it.
    pub(in crate::hotseat_match) fn canonical_words(&self) -> Vec<u32> {
        let Self {
            caption,
            rows,
            row_words,
            bars,
        } = self;
        let RowProducerWords {
            swap_phase_98,
            swap_row_9c,
            position_a0,
            velocity_a4,
            remove_row_a8,
            removal_phase_ac,
        } = *row_words;
        let BarWords {
            current_b0,
            target_b4,
            hold_b8,
        } = *bars;
        let CaptionRing {
            slots,
            write_124,
            read_128,
            phase_12c,
            elapsed_130,
            fraction_134,
        } = caption;
        let mut words = Vec::with_capacity(1 + rows.len() + 6 + 3 + 5 + CAPTION_SLOTS * 33);
        words.push(rows.len() as u32);
        words.extend_from_slice(rows);
        words.extend([
            swap_phase_98 as u32,
            swap_row_9c as u32,
            position_a0 as u32,
            velocity_a4 as u32,
            remove_row_a8 as u32,
            removal_phase_ac as u32,
            current_b0 as u32,
            target_b4 as u32,
            hold_b8 as u32,
            *write_124 as u32,
            *read_128 as u32,
            *phase_12c,
            *elapsed_130 as u32,
            *fraction_134 as u32,
        ]);
        for slot in slots {
            if let Some(Caption {
                selector,
                text,
                actor_status,
                private_to,
            }) = slot
            {
                words.extend([1, *selector]);
                for bytes in text.chunks(4) {
                    let mut packed = [0; 4];
                    packed[..bytes.len()].copy_from_slice(bytes);
                    words.push(u32::from_le_bytes(packed));
                }
                if let Some((team, status)) = actor_status {
                    words.extend([1, *team, status.physical, status.selected_stock as u32]);
                    words.extend([
                        u32::from(status.fuse_seconds.is_some()),
                        status.fuse_seconds.unwrap_or(0) as u32,
                    ]);
                    words.extend([
                        u32::from(status.high_bounce.is_some()),
                        u32::from(status.high_bounce.unwrap_or(false)),
                    ]);
                    words.extend([
                        u32::from(status.quantity.is_some()),
                        status.quantity.unwrap_or(0) as u32,
                    ]);
                } else {
                    words.extend([0; 10]);
                }
                words.push(private_to.unwrap_or(0));
            } else {
                words.push(0);
                words.extend([0; 33]);
            }
        }
        words
    }

    pub(in crate::hotseat_match) fn caption_42d(&mut self, selector: u32, text: &[u8]) -> bool {
        self.caption.enqueue_42d(selector, text)
    }

    ///4151a0's45cf70 crate text, in the collecting team's selector.
    pub(in crate::hotseat_match) fn pickup_42d(
        &mut self,
        team: u32,
        text: &[u8],
        private: bool,
    ) -> bool {
        self.caption
            .enqueue_private_42d(team.wrapping_add(0x10), text, private.then_some(team))
    }

    ///41a540 uses exactly the same42d ring and selector23 as text captions.
    ///The producer resolves the common public baseformat's leading! once;
    ///the per-view formatter strips it and clips only after hiding stock.
    pub(in crate::hotseat_match) fn actor_status_42d(
        &mut self,
        team: u32,
        status: ActorStatus,
        flush: bool,
    ) -> bool {
        self.caption.enqueue(
            Caption {
                selector: 23,
                text: [0; CAPTION_BYTES + 1],
                actor_status: Some((team, status)),
                private_to: None,
            },
            flush,
        )
    }

    pub(in crate::hotseat_match) fn caption_phase_12c(&self) -> u32 {
        self.caption.phase_12c
    }

    ///Borrow the actual current42d/428410 recipient, including phase0. The
    ///draw admission tests12c; no ring clone, new counter or schema is created.
    pub(in crate::hotseat_match) fn caption_presentation(&self) -> Option<(u32, i32, &Caption)> {
        let caption = self.caption.slots[self.caption.read_128].as_ref()?;
        Some((self.caption.phase_12c, self.caption.fraction_134, caption))
    }

    pub(in crate::hotseat_match) fn team_rows(&self) -> &[u32] {
        &self.rows
    }

    pub(in crate::hotseat_match) fn ready(&self) -> bool {
        self.bars.current_b0 == ONE
    }

    ///427ce0 always writes the target BEFORE returning the current-state test.
    pub(in crate::hotseat_match) fn request_bars(&mut self) -> bool {
        self.bars.target_b4 = ONE;
        self.ready()
    }

    ///439c80 event422 calls427d00. A repeated event does not restart the hold.
    pub(in crate::hotseat_match) fn record_422(&mut self) {
        if self.bars.hold_b8 == 0 {
            self.bars.hold_b8 = 50;
        }
    }

    fn first_inversion(&self, team_value: &mut impl FnMut(u32) -> i32) -> Option<usize> {
        self.rows.windows(2).position(|pair| {
            if pair[0] == 0 || pair[1] == 0 {
                return false;
            }
            //Both native scans read right4159d0 first, then left, comparing
            //signed team values. A hole never bridges two nonadjacent rows.
            let right = team_value(pair[1]);
            let left = team_value(pair[0]);
            right > left
        })
    }

    ///427730 predicate, before the separate427ce0 readiness request.
    pub(in crate::hotseat_match) fn sort_needed(
        &self,
        mut team_value: impl FnMut(u32) -> i32,
    ) -> bool {
        self.first_inversion(&mut team_value).is_some()
    }

    ///4277c0 producer only. A pending swap returns before querying health;
    ///the caller has already executed427730 and427ce0 in native order.
    pub(in crate::hotseat_match) fn start_sort_if_idle(
        &mut self,
        mut team_value: impl FnMut(u32) -> i32,
    ) -> Option<usize> {
        if self.row_words.swap_row_9c >= 0 {
            return None;
        }
        let row = self.first_inversion(&mut team_value)?;
        self.row_words.swap_phase_98 = 0;
        self.row_words.swap_row_9c = row as i32;
        Some(row)
    }

    fn last_zero_health_row(
        &self,
        team_health: &mut impl FnMut(u32) -> i32,
    ) -> Option<(usize, u32)> {
        self.rows
            .iter()
            .enumerate()
            .rev()
            .find_map(|(row, &team)| (team != 0 && team_health(team) == 0).then_some((row, team)))
    }

    ///427850 predicate only, before the controller's427ce0 bar request.
    ///It must remain observable while an earlier removal is still animating.
    pub(in crate::hotseat_match) fn removal_needed(
        &self,
        mut team_health: impl FnMut(u32) -> i32,
    ) -> bool {
        self.last_zero_health_row(&mut team_health).is_some()
    }

    ///4278a0 producer only.43aa40 calls it after427850 AND successful427ce0.
    ///A nonzero ac returns before another4159d0 scan or any caption/RNG call.
    pub(in crate::hotseat_match) fn start_removal_if_idle(
        &mut self,
        mut team_health: impl FnMut(u32) -> i32,
    ) -> Option<(usize, u32)> {
        if self.row_words.removal_phase_ac != 0 {
            return None;
        }
        let (row, team) = self.last_zero_health_row(&mut team_health)?;
        self.row_words.position_a0 = 0;
        self.row_words.velocity_a4 = 0;
        self.row_words.removal_phase_ac = 1;
        self.row_words.remove_row_a8 = row as i32;
        Some((row, team))
    }

    ///427e70's row placement for each nonzero retained identity, in root108
    ///order. Offsets are16.16 multiples of its0x12-pixel row pitch, y downward
    ///from the stack bottom, so the last live row sits at -1 and0 is off the
    ///screen edge. The b0 bar visibility term is not applied: the port keeps
    ///the stack raised.
    pub(in crate::hotseat_match) fn row_placements(&self) -> Vec<(u32, [i32; 2])> {
        let words = &self.row_words;
        let live = self.rows.iter().filter(|&&team| team != 0).count() as i32;
        let mut base = live.wrapping_mul(ONE).wrapping_neg();
        //427ec4: the bouncing second phase lowers the whole stack.
        if words.removal_phase_ac == 2 {
            base = base.wrapping_add(words.position_a0);
        }
        //427f5e: 42c6f0 of the signed half phase, a half-circle swing.
        let swing = w2_sim::hotseat_match::phase_vector((words.swap_phase_98 / 2) as u16).x;
        let mut result = Vec::new();
        for (row, &team) in self.rows.iter().enumerate() {
            //A hole draws nothing but still consumes its pitch step.
            if team == 0 {
                continue;
            }
            let row = row as i32;
            let mut offset = [0, row.wrapping_mul(ONE)];
            if words.swap_row_9c >= 0 {
                let even = words.swap_row_9c & 1 == 0;
                if row == words.swap_row_9c {
                    offset[0] = if even { swing } else { swing.wrapping_neg() };
                    offset[1] = offset[1].wrapping_add(words.swap_phase_98);
                } else if row.wrapping_sub(words.swap_row_9c) == 1 {
                    offset[0] = if even { swing.wrapping_neg() } else { swing };
                    offset[1] = offset[1].wrapping_sub(words.swap_phase_98);
                }
            } else if words.removal_phase_ac != 0 && words.remove_row_a8 == row {
                //428013: the falling row, and every later row, keep this drop.
                let drop = if words.removal_phase_ac == 1 {
                    words.position_a0
                } else {
                    ONE
                };
                base = base.wrapping_add(drop);
            }
            offset[1] = offset[1].wrapping_add(base);
            result.push((team, offset));
        }
        result
    }

    ///4279f0's row-identity effects. The health bar fraction smoothing in the
    ///same native method belongs to its existing HUD owner, not row membership.
    pub(in crate::hotseat_match) fn rows_3ea(&mut self) -> RowEffects {
        //4279f0 starts with the actual50-work-visit hold, not elapsed time.
        if self.bars.hold_b8 != 0 {
            self.bars.hold_b8 = self.bars.hold_b8.wrapping_sub(1);
            if self.bars.hold_b8 == 0 {
                self.bars.target_b4 = 0;
            }
        }
        let mut effects = RowEffects::default();
        let words = &mut self.row_words;
        if words.swap_row_9c >= 0 {
            words.swap_phase_98 = words.swap_phase_98.wrapping_add(0xf5c);
            if words.swap_phase_98 >= ONE {
                let row = words.swap_row_9c as usize;
                self.rows.swap(row, row + 1);
                words.swap_row_9c = -1;
                effects.swapped = Some([row, row + 1]);
            }
        }
        match words.removal_phase_ac {
            1 => {
                words.velocity_a4 = words.velocity_a4.wrapping_add(0x20c);
                words.position_a0 = words.position_a0.wrapping_add(words.velocity_a4);
                if words.position_a0 >= ONE {
                    words.removal_phase_ac = 2;
                    words.position_a0 = 0;
                    words.velocity_a4 = 0;
                }
            }
            2 => {
                words.velocity_a4 = words.velocity_a4.wrapping_add(0x20c);
                words.position_a0 = words.position_a0.wrapping_add(words.velocity_a4);
                if words.position_a0 >= ONE {
                    effects.bounce_amplitude =
                        Some(words.velocity_a4.wrapping_abs().wrapping_mul(4));
                    words.position_a0 = ONE;
                    //IMUL3 plus signed /4 towardzero, followed by NEG.
                    words.velocity_a4 = (words.velocity_a4.wrapping_mul(3) / 4).wrapping_neg();
                    if words.velocity_a4.wrapping_abs() < 0x28f {
                        let row = words.remove_row_a8 as usize;
                        self.rows[row] = 0;
                        words.removal_phase_ac = 0;
                        effects.removed = Some(row);
                    }
                }
            }
            _ => {}
        }
        //427c7e: signed difference/absolute, snap at1999 inclusive; otherwise
        //the two comparisons are sequential, exactly as the original body.
        let distance = self
            .bars
            .target_b4
            .wrapping_sub(self.bars.current_b0)
            .wrapping_abs();
        if distance <= 0x1999 {
            self.bars.current_b0 = self.bars.target_b4;
        } else {
            if self.bars.current_b0 < self.bars.target_b4 {
                self.bars.current_b0 = self.bars.current_b0.wrapping_add(0xccc);
            }
            if self.bars.current_b0 > self.bars.target_b4 {
                self.bars.current_b0 = self.bars.current_b0.wrapping_sub(0xccc);
            }
        }
        effects
    }

    ///428650 calls this AFTER4279f0,428540 and426c80 on actual3ea.
    ///Keep it separate so an intervening genuine42d emission is not reordered.
    pub(in crate::hotseat_match) fn captions_3ea(&mut self) {
        self.caption.visit_428410();
    }
}

mod captions;

#[cfg(test)]
mod pickup_tests {
    use super::*;

    #[test]
    fn a_pickup_caption_uses_the_team_selector_and_keeps_its_privacy() {
        let mut hud = RootHud::new(2).unwrap();
        let before = hud.canonical_words();
        assert!(hud.pickup_42d(2, b"1x Bazooka", true));
        let (_, _, caption) = hud.caption_presentation().unwrap();
        assert_eq!(caption.selector, 0x12);
        assert_eq!(&caption.text[..10], b"1x Bazooka");
        assert_eq!(caption.private_to, Some(2));
        assert_ne!(hud.canonical_words(), before);
        let mut hud = RootHud::new(2).unwrap();
        assert!(hud.pickup_42d(1, b"+25", false));
        assert_eq!(hud.caption_presentation().unwrap().2.private_to, None);
        assert_eq!(hud.canonical_words().len(), before.len());
    }
}

#[cfg(test)]
mod row_placement_tests {
    use super::*;

    #[test]
    fn an_eliminated_row_falls_out_and_the_stack_closes_over_it() {
        let mut hud = RootHud::new(2).unwrap();
        assert_eq!(
            hud.row_placements(),
            vec![(1, [0, -2 * ONE]), (2, [0, -ONE])]
        );
        let health = |team: u32| if team == 2 { 0 } else { 100 };
        assert_eq!(hud.start_removal_if_idle(health), Some((1, 2)));
        let mut fallen = false;
        let mut visits = 0;
        loop {
            assert!(visits < 200, "the removal never retires its row");
            hud.rows_3ea();
            visits += 1;
            if hud.team_rows()[1] == 0 {
                break;
            }
            let placements = hud.row_placements();
            let [(1, [0, kept]), (2, [0, removed])] = placements[..] else {
                panic!("both rows draw until the removal ends: {placements:?}");
            };
            //The remaining row bounces within its own slot.
            assert!((-2 * ONE..=-ONE).contains(&kept));
            //From zero the row is past the stack bottom, off the screen edge.
            if fallen {
                assert!(removed >= 0, "a fallen row reappears");
            }
            fallen |= removed >= 0;
        }
        assert!(fallen);
        assert_eq!(hud.team_rows(), &[1, 0]);
        assert_eq!(hud.row_placements(), vec![(1, [0, -ONE])]);
    }

    #[test]
    fn a_swap_exchanges_rows_through_a_side_arc() {
        let mut hud = RootHud::new(2).unwrap();
        assert_eq!(hud.start_sort_if_idle(|team| team as i32), Some(0));
        for _ in 0..8 {
            hud.rows_3ea();
        }
        let placements = hud.row_placements();
        let [(1, [upper_x, upper_y]), (2, [lower_x, lower_y])] = placements[..] else {
            panic!("both rows stay visible during a swap: {placements:?}");
        };
        assert!(upper_x > 0 && lower_x == -upper_x);
        assert!(upper_y > -2 * ONE && lower_y < -ONE);
        while hud.team_rows() != [2, 1] {
            hud.rows_3ea();
        }
        assert_eq!(
            hud.row_placements(),
            vec![(2, [0, -2 * ONE]), (1, [0, -ONE])]
        );
    }
}
