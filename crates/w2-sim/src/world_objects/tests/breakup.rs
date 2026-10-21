use super::*;
use crate::fire_hazards::*;
use crate::random::GameRandomStream;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Blast(FireBlast),
    Flame(FlameSeed),
    Effect(FireEffect),
    Draw(GameRandomStream),
    Sheep([u32; 11]),
}
#[derive(Default)]
struct Host {
    calls: Log<Call>,
    allocation: bool,
    fail: bool,
}
impl FireWorld for Host {
    type Error = &'static str;
    fn random(&mut self, stream: GameRandomStream) -> u32 {
        self.calls.push(Call::Draw(stream));
        0
    }
    fn gravity(&self) -> i32 {
        0
    }
    fn wind(&self) -> i32 {
        0
    }
    fn ground_solid(&mut self, _: i32, _: i32) -> Result<bool, Self::Error> {
        panic!("no independent physics")
    }
    fn retirement_solid(&mut self, _: i32, _: i32) -> Result<bool, Self::Error> {
        panic!("no retirement query")
    }
    fn retirement_line(&self) -> i32 {
        0
    }
    fn frame_counter(&self) -> i32 {
        0
    }
    fn live_flames(&self) -> i32 {
        0
    }
    fn candidate_count(&self) -> usize {
        0
    }
    fn candidate(&self, _: usize) -> Option<FireCandidate> {
        None
    }
    fn contact(&mut self, _: &mut FlameState, _: usize, _: FireHit) -> Result<(), Self::Error> {
        panic!("blast owns contact")
    }
    fn construct(&mut self, seed: FlameSeed) -> Result<bool, Self::Error> {
        self.calls.push(Call::Flame(seed));
        Ok(self.allocation)
    }
    fn blast(&mut self, _: Option<&mut FlameState>, blast: FireBlast) -> Result<(), Self::Error> {
        self.calls.push(Call::Blast(blast));
        if self.fail { Err("blast") } else { Ok(()) }
    }
    fn stamp(&mut self, _: FireMaskTier, _: i32, _: i32) -> Result<(), Self::Error> {
        panic!("shared blast owns terrain")
    }
    fn activity(&mut self) {
        panic!("constructors own activity")
    }
    fn particle(&mut self, _: FireParticle) {
        panic!("no synthetic particles")
    }
    fn effect(&mut self, effect: FireEffect) {
        self.calls.push(Call::Effect(effect));
    }
    fn position_notice(&mut self, _: u32, _: GroundPosition) {
        panic!("no independent notices")
    }
}
impl CrateBreakupHost for Host {
    fn construct_breakup_sheep(&mut self, packet: [u32; 11]) -> Result<bool, Self::Error> {
        self.calls.push(Call::Sheep(packet));
        Ok(self.allocation)
    }
}
#[test]
fn breakup_orders_synchronous_blast_four_attempts_direction_draw_constructor_and_cue_even_on_allocation_failure()
 {
    let position = GroundPosition::new(123 << 16, 45 << 16);
    for allocated in [false, true] {
        let mut direction = CrateDirectionBag::default();
        let mut host = Host {
            allocation: allocated,
            ..Default::default()
        };
        emit_crate_breakup(position, 19, false, &mut direction, &mut host).unwrap();
        assert_eq!(
            host.calls[0],
            Call::Blast(FireBlast {
                position: GroundPosition {
                    y: 61 << 16,
                    ..position
                },
                effect_word: 1,
                impulse_percent: 100,
                power: 50,
                flags: 0
            })
        );
        for (n, (x, y)) in [
            (-0x80000, -0x80000),
            (0x80000, -0x80000),
            (-0x80000, 0x80000),
            (0x80000, 0x80000),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                host.calls[n + 1],
                Call::Flame(FlameSeed {
                    words: [position.x, position.y, x, y, 0, 4, 1, 3000, 100, 5]
                })
            );
        }
        assert_eq!(
            host.calls[5],
            Call::Effect(FireEffect {
                position,
                words: [0x1b, 2, 65536, 65536, 0]
            })
        );
        assert_eq!(host.calls[6], Call::Draw(GameRandomStream::State1138));
        assert_eq!(
            host.calls[7],
            Call::Sheep([
                0,
                0,
                position.x as u32,
                position.y as u32,
                0x18000,
                (-0x80000_i32) as u32,
                0x3c00000,
                0x15c0000,
                0,
                0,
                0
            ])
        );
        assert_eq!(
            host.calls[8],
            Call::Effect(FireEffect {
                position,
                words: [0x12, 2, 65536, 65536, 0]
            })
        );
        assert_eq!(host.calls.len(), 9);
        assert_eq!(direction.canonical_words(), [1, 1, 1, 0, 0, 1]);
    }
}
#[test]
fn selector_speech_and_direction_bag_recycle_do_not_use_weapon_aliases_or_unrelated_streams() {
    let position = GroundPosition { x: 0, y: 0 };
    for (selector, cue) in [
        (4, Some(0x13)),
        (34, Some(0x47)),
        (35, Some(0x1d)),
        (41, Some(0x11)),
        (42, Some(0x21)),
        (44, Some(0x45)),
        (0, None),
        (-1, None),
    ] {
        let mut host = Host::default();
        let mut direction = CrateDirectionBag::default();
        let before = direction;
        emit_crate_breakup(position, selector, false, &mut direction, &mut host).unwrap();
        assert_eq!(direction, before);
        assert_eq!(host.calls.len(), 6 + usize::from(cue.is_some()));
        if let Some(cue) = cue {
            assert_eq!(
                host.calls[6],
                Call::Effect(FireEffect {
                    position,
                    words: [cue, 2, 65536, 65536, 0]
                })
            );
        }
    }
    let mut direction = CrateDirectionBag::default();
    assert_eq!(
        [
            direction.deal(0xffff0100),
            direction.deal(0),
            direction.deal(0),
            direction.deal(0)
        ],
        [1, 0, 1, 0]
    );
    let mut host = Host {
        fail: true,
        ..Default::default()
    };
    assert_eq!(
        emit_crate_breakup(position, 19, false, &mut direction, &mut host),
        Err("blast")
    );
    assert_eq!(
        host.calls.len(),
        1,
        "a failed shared blast cannot consume a child/direction draw"
    );
}
