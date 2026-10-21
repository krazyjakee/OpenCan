//! Cached438d30. The ordinary next-turn caller supplies its actual input word;
//! no alternate wind clock, seed or rejection shortcut is introduced here.
pub trait WindHost {
    type Error;
    fn draw_wind(&mut self) -> Result<u32, Self::Error>;
    fn current_wind(&mut self) -> Result<i32, Self::Error>;
    fn publish_wind(&mut self, value: i32) -> Result<(), Self::Error>;
}

pub fn select_wind<H: WindHost>(
    query_word: i32,
    strength: u8,
    host: &mut H,
) -> Result<i32, H::Error> {
    let mut candidate = 0;
    for attempt in 0..10 {
        let draw = host.draw_wind()?;
        let bias = 0x3c0_i32.wrapping_sub(query_word >> 16).wrapping_mul(15) / 0x780;
        let raw = bias
            .wrapping_sub(10)
            .wrapping_add(((draw & 0xff) % 0x15) as i32);
        candidate = (raw.clamp(-10, 10) << 16) / 0x23;
        //The tenth draw skips the registry getter. Rejection compares the
        //UNSCALED candidate to the actual current force, even at strength0.
        if attempt == 9 || candidate.wrapping_sub(host.current_wind()?).wrapping_abs() >= 0x1999 {
            break;
        }
    }
    let selected = candidate.wrapping_mul(i32::from(strength)) / 100;
    host.publish_wind(selected)?;
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::{GameRandomStream, GameRandomStreams};
    struct Host {
        random: GameRandomStreams,
        current: i32,
        draws: usize,
        getters: usize,
        published: Option<i32>,
    }
    impl WindHost for Host {
        type Error = ();
        fn draw_wind(&mut self) -> Result<u32, ()> {
            self.draws += 1;
            Ok(self.random.next_u32(GameRandomStream::State1138))
        }
        fn current_wind(&mut self) -> Result<i32, ()> {
            self.getters += 1;
            Ok(self.current)
        }
        fn publish_wind(&mut self, v: i32) -> Result<(), ()> {
            assert!(
                self.published.replace(v).is_none(),
                "wind must publish exactly once"
            );
            Ok(())
        }
    }
    #[test]
    fn calm_wind_keeps_rejection_draws_and_only_advances_shared1138() {
        for strength in [0, 50, 100] {
            let mut h = Host {
                random: GameRandomStreams::new(0),
                current: 0,
                draws: 0,
                getters: 0,
                published: None,
            };
            let expected = -14979 * i32::from(strength) / 100;
            assert_eq!(select_wind(960 << 16, strength, &mut h).unwrap(), expected);
            assert_eq!((h.draws, h.getters), (3, 3));
            assert_eq!(h.published, Some(expected));
            assert_eq!(h.random.states().state_1138, 3519870697);
            assert_eq!(h.random.states().state_113c, 0);
            assert_eq!(h.random.states().state_30c8, 0);
        }
    }
    #[test]
    fn selected_input_word_changes_bias_before_clamp_and_signed_division() {
        for (x, force) in [(0, 14979), (1920 << 16, -11234)] {
            let mut h = Host {
                random: GameRandomStreams::new(0),
                current: 0,
                draws: 0,
                getters: 0,
                published: None,
            };
            assert_eq!(select_wind(x, 100, &mut h).unwrap(), force);
            assert_eq!(h.draws, 1);
            assert_eq!(h.published, Some(force));
        }
    }
    #[test]
    fn tenth_candidate_is_published_without_an_eleventh_draw_or_tenth_getter() {
        struct Repeated {
            draws: u32,
            getters: u32,
            published: Option<i32>,
        }
        impl WindHost for Repeated {
            type Error = ();
            fn draw_wind(&mut self) -> Result<u32, ()> {
                self.draws += 1;
                Ok(10)
            }
            fn current_wind(&mut self) -> Result<i32, ()> {
                self.getters += 1;
                Ok(0)
            }
            fn publish_wind(&mut self, v: i32) -> Result<(), ()> {
                self.published = Some(v);
                Ok(())
            }
        }
        let mut h = Repeated {
            draws: 0,
            getters: 0,
            published: None,
        };
        assert_eq!(select_wind(960 << 16, 100, &mut h).unwrap(), 0);
        assert_eq!((h.draws, h.getters, h.published), (10, 9, Some(0)));
    }
}
