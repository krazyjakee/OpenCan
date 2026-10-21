//! Original `0x41d150` standing-worm fidgets and the `0x41fdb0` base idle pose.
//!
//! 41d3c0 calls 41d150 unconditionally after its 41d81f/418a80 camera prefix
//! and before the provider 51e step. Only an uncontrolled, tool-free mode-65
//! actor whose CURRENT provider resource is breath 28 participates. A nonzero
//! actor+288 countdown decrements and returns; otherwise the visit waits for
//! the looping breath phase to come within 0x1999 of its wrap, then draws the
//! gameplay stream 45ca70 (shared 1138) once for the next 200..299 countdown.
//! Accumulated damage 1ec selects one hurt fidget (3f above 25, else 4e) and
//! clears 1ec without a second draw; otherwise a second 1138 draw, shifted by
//! eight, selects from the fixed 402a10/402a90 weighted list below. The caller
//! appends the fidget and then the 41fdb0 base idle resource to the SAME
//! provider, and promotes the actor's common registry rank (the 288+808 table).

use super::PreparedControl;
use crate::random::{GameRandomStream, GameRandomStreams};

/// 41d150's 402a10 insertion order and weights. Every weight is positive and
/// every ID distinct, so 402a10 accepts all thirteen rows.
pub const FIDGET_WEIGHTS: [(u32, i32); 13] = [
    (0x30, 50),
    (0x33, 20),
    (0x36, 50),
    (0x39, 20),
    (0x3c, 20),
    (0x42, 30),
    (0x45, 50),
    (0x48, 20),
    (0x4b, 30),
    (0x51, 20),
    (0x54, 5),
    (0x57, 5),
    (0x5a, 5),
];

/// Hurt fidget for retained damage above 25.
pub const HEAVY_HURT_FIDGET: u32 = 0x3f;
/// Hurt fidget for any other nonzero retained damage.
pub const LIGHT_HURT_FIDGET: u32 = 0x4e;

/// Every fidget resource 41d150 can append, in table order then hurt order.
pub const FIDGET_RESOURCES: [u32; 15] = [
    0x30,
    0x33,
    0x36,
    0x39,
    0x3c,
    0x42,
    0x45,
    0x48,
    0x4b,
    0x51,
    0x54,
    0x57,
    0x5a,
    HEAVY_HURT_FIDGET,
    LIGHT_HURT_FIDGET,
];

/// One completed 41d150 visit that appended provider work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdleFidget {
    pub fidget: u32,
    /// 41fdb0's base idle resource, appended after the fidget.
    pub base: u32,
}

/// 41fdb0: nonzero actor+148 selects 5d, the 415dd0 team gate 10f, then
/// roster health (415a50) below 30 selects breath 2b, otherwise breath 28.
/// Its leading provider +0xc read has no consumer.
pub const fn base_idle_resource(word_148: u32, team_gate: u32, health: i32) -> u32 {
    if word_148 != 0 {
        0x5d
    } else if team_gate != 0 {
        0x10f
    } else if health < 30 {
        0x2b
    } else {
        0x28
    }
}

/// 402a90 masks its argument to 16 bits and returns the first row whose signed
/// cumulative16.16 threshold exceeds it. The last threshold is exactly 65536,
/// so the fixed list always selects.
pub fn weighted_fidget(argument: u32) -> u32 {
    let total: i32 = FIDGET_WEIGHTS.iter().map(|&(_, weight)| weight).sum();
    let argument = (argument & 0xffff) as i32;
    let mut cumulative = 0;
    for (resource, weight) in FIDGET_WEIGHTS {
        cumulative += weight;
        if (cumulative << 16) / total > argument {
            return resource;
        }
    }
    FIDGET_WEIGHTS[FIDGET_WEIGHTS.len() - 1].0
}

impl PreparedControl {
    /// One 41d150 visit. `countdown_288` is the caller-retained actor+288
    /// word. The team gate is the 415dd0 flag already bound for this visit;
    /// actor+148 is the ordinary profile's constructor zero.
    pub fn advance_match_fidget(
        &mut self,
        countdown_288: &mut i32,
        random: &mut GameRandomStreams,
    ) -> Option<IdleFidget> {
        let words = &self.movement.words;
        let provider = words.provider.current;
        if words.control.word_13c != 0
            || self.tools.word_140 != 0
            || words.body.contact.landing.entry.word_8c != 0x65
            || provider.resource_8 != 0x28
        {
            return None;
        }
        if *countdown_288 != 0 {
            *countdown_288 = countdown_288.wrapping_sub(1);
            return None;
        }
        if 0x10000 - (provider.phase_c & 0xffff) as i32 > 0x1999 {
            return None;
        }
        let draw = random.next_u32(GameRandomStream::State1138);
        *countdown_288 = ((draw & 0xffff) % 100 + 200) as i32;
        let fidget = if self.combat.damage_1ec != 0 {
            let hurt = if self.combat.damage_1ec > 0x19 {
                HEAVY_HURT_FIDGET
            } else {
                LIGHT_HURT_FIDGET
            };
            self.combat.damage_1ec = 0;
            hurt
        } else {
            weighted_fidget(random.next_u32(GameRandomStream::State1138) >> 8)
        };
        let health = self.health.map_or(0, |health| health.current);
        Some(IdleFidget {
            fidget,
            base: base_idle_resource(0, self.movement.idle_team_gate, health),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_list_uses_sixteen_bit_cumulative_thresholds_over_the_325_total() {
        assert_eq!(FIDGET_WEIGHTS.iter().map(|row| row.1).sum::<i32>(), 325);
        // First threshold is floor(50 * 65536 / 325) = 10082.
        assert_eq!(weighted_fidget(0), 0x30);
        assert_eq!(weighted_fidget(10081), 0x30);
        assert_eq!(weighted_fidget(10082), 0x33);
        // Only the low sixteen bits participate.
        assert_eq!(weighted_fidget(0xabcd_0000 | 10082), 0x33);
        assert_eq!(weighted_fidget(0xffff), 0x5a);
        assert_eq!(weighted_fidget(u32::MAX), 0x5a);
        // 320 of 325 precede the last row: floor(320 * 65536 / 325) = 64527.
        assert_eq!(weighted_fidget(64526), 0x57);
        assert_eq!(weighted_fidget(64527), 0x5a);
    }

    #[test]
    fn base_idle_checks_148_then_team_gate_then_signed_health_below_thirty() {
        assert_eq!(base_idle_resource(1, 1, 0), 0x5d);
        assert_eq!(base_idle_resource(0, 2, 0), 0x10f);
        assert_eq!(base_idle_resource(0, 0, 29), 0x2b);
        assert_eq!(base_idle_resource(0, 0, -5), 0x2b);
        assert_eq!(base_idle_resource(0, 0, 30), 0x28);
    }
}
