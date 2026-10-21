//!458680 breakup: synchronous blast, four flames, selector tail and speech.
//!This is independent of4151a0 collection; it NEVER grants ammunition.
use crate::{
    fire_hazards::{FireBlast, FireEffect, FireWorld, FlameSeed},
    ground_step::GroundPosition,
    random::GameRandomStream,
};

///4403e0 initializes one0 and one1 in Main1028, with an independent dealt
///list.4588fa draws1138 first, shifts8, then uses low16 modulo available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateDirectionBag {
    deck: crate::random::DealDeck<u32, 2>,
}
impl Default for CrateDirectionBag {
    fn default() -> Self {
        Self {
            deck: crate::random::DealDeck::new([0, 1], 2, 0),
        }
    }
}
impl CrateDirectionBag {
    pub fn deal(&mut self, draw: u32) -> u32 {
        self.deck.deal((draw >> 8) & 0xffff)
    }
    pub fn canonical_words(self) -> [u32; 6] {
        let mut words = [0; 6];
        self.deck.write_words(&mut words);
        words
    }
}

pub trait CrateBreakupHost: FireWorld {
    ///The Main8e5c immutable anonymous descriptor, not a selected weapon ID.
    ///The common constructor/placement/blast completes before this returns.
    fn construct_breakup_sheep(&mut self, packet: [u32; 11]) -> Result<bool, Self::Error>;
}

pub fn emit_crate_breakup<H: CrateBreakupHost>(
    position: GroundPosition,
    selector: i32,
    priority_phase: bool,
    direction: &mut CrateDirectionBag,
    host: &mut H,
) -> Result<(), H::Error> {
    host.blast(
        None,
        FireBlast {
            position: GroundPosition::new(position.x, position.y.wrapping_add(16 << 16)),
            effect_word: 1,
            impulse_percent: 100,
            power: 50,
            flags: 0,
        },
    )?;
    for (x, y) in [
        (-0x80000, -0x80000),
        (0x80000, -0x80000),
        (-0x80000, 0x80000),
        (0x80000, 0x80000),
    ] {
        host.construct(FlameSeed {
            words: [position.x, position.y, x, y, 0, 4, 1, 3000, 100, 5],
        })?;
    }
    host.effect(FireEffect {
        position,
        words: [0x1b, 2, 65536, 65536, 0],
    });
    if matches!(selector, 19 | 20 | 39 | 43) || priority_phase {
        let facing = direction.deal(host.random(GameRandomStream::State1138));
        host.construct_breakup_sheep([
            0,
            0,
            position.x as u32,
            position.y as u32,
            if facing == 0 {
                0x18000
            } else {
                (-0x18000_i32) as u32
            },
            (-0x80000_i32) as u32,
            0x3c00000,
            0x15c0000,
            0,
            0,
            0,
        ])?;
        host.effect(FireEffect {
            position,
            words: [0x12, 2, 65536, 65536, 0],
        });
    } else if let Some(cue) = match selector {
        4 => Some(0x13),
        34 => Some(0x47),
        35 => Some(0x1d),
        41 => Some(0x11),
        42 => Some(0x21),
        44 => Some(0x45),
        _ => None,
    } {
        host.effect(FireEffect {
            position,
            words: [cue, 2, 65536, 65536, 0],
        });
    }
    Ok(())
}
