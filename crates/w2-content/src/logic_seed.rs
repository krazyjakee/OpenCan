//! Pure numeric boundary for frontend 0x41f6df's LogicSeed producer.
//!
//! The saved instructions reseed the CRT from the full 32-bit time result,
//! draw once, read a profile seed with the derived fallback, write its next
//! recurrence value, and return the old seed. Profile read/write semantics
//! follow the saved call signatures and Worms2/LogicSeed strings; this module
//! does not implement MFC storage, profile parsing, persistence failure or time.

use crate::FrontendRandom;

const MULTIPLIER: u32 = 0x3cbf;
const INCREMENT: u32 = 0x3c6e_f35f;

/// Numeric output of one producer visit, before the caller writes its profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogicSeed {
    /// The old profile word, or the fallback when the profile word is absent.
    pub seed: u32,
    /// The word submitted to the original profile write; it is not the return.
    pub next_profile: u32,
    /// Post-one-draw CRT state, retained separately from the selected seed.
    pub frontend_state: u32,
}

/// Resolve exactly one original producer call from explicitly supplied inputs.
///
/// `epoch_seconds` carries all bits of the original 32-bit time result, including
/// signed/high-bit values. `Some(0)` is a valid retained seed. The caller owns
/// reading and persisting the profile; this function has no external state.
///
/// Fresh preparation calls the producer once in 0x426f1b and again in 0x479683.
/// The caller chains the first `next_profile` into the second call and supplies
/// each time result explicitly. Results continuation 0x4780e2 calls it once.
/// No call count, second reading of time or implicit seed policy is invented.
pub const fn resolve(epoch_seconds: u32, retained_profile: Option<u32>) -> LogicSeed {
    let mut frontend = FrontendRandom::new(epoch_seconds);
    let fallback = advance(frontend.next_u15() as u32);
    let seed = match retained_profile {
        Some(seed) => seed,
        None => fallback,
    };
    LogicSeed {
        seed,
        next_profile: advance(seed),
        frontend_state: frontend.state(),
    }
}

const fn advance(seed: u32) -> u32 {
    seed.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT)
}

#[cfg(test)]
mod tests {
    use super::{LogicSeed, resolve};

    #[test]
    fn absent_profile_uses_one_crt_draw_and_full_wrapping_fallback_words() {
        // Fixed synthetic arithmetic vectors composed from saved 41f6df and
        // the already recovered CRT recurrence, not a profile API capture.
        for (epoch, state, seed, next_profile) in [
            (0, 0x0026_9ec3, 0x3c77_f7b9, 0x7800_2266),
            (1, 0x0029_e2c0, 0x3c78_adf6, 0xa33e_65e9),
            (u32::MAX, 0x0023_5ac6, 0x3c77_417c, 0x4cc1_dee3),
            (0x8000_0000, 0x8026_9ec3, 0x3c77_f7b9, 0x7800_2266),
            (0x7fff_ffff, 0x8023_5ac6, 0x3c77_417c, 0x4cc1_dee3),
            (0xdead_beef, 0xc7a1_ddf6, 0x4d6e_207e, 0xd136_b961),
        ] {
            assert_eq!(
                resolve(epoch, None),
                LogicSeed {
                    seed,
                    next_profile,
                    frontend_state: state
                }
            );
        }
    }

    #[test]
    fn retained_profile_overrides_the_fallback_including_zero_without_skipping_the_draw() {
        for (seed, next_profile) in [
            (0, 0x3c6e_f35f),
            (1, 0x3c6f_301e),
            (u32::MAX, 0x3c6e_b6a0),
            (0x8000_0000, 0xbc6e_f35f),
            (0x7fff_ffff, 0xbc6e_b6a0),
            (0xdead_beef, 0x18d0_6bb0),
        ] {
            for (epoch, frontend_state) in [(0, 0x0026_9ec3), (0xdead_beef, 0xc7a1_ddf6)] {
                assert_eq!(
                    resolve(epoch, Some(seed)),
                    LogicSeed {
                        seed,
                        next_profile,
                        frontend_state
                    }
                );
            }
        }
        assert_ne!(resolve(0, None).seed, resolve(0, Some(0)).seed);
    }

    #[test]
    fn fresh_two_call_preparation_returns_the_second_old_seed_and_persists_the_third_word() {
        let first = resolve(0, None);
        assert_eq!(first.seed, 0x3c77_f7b9);
        assert_eq!(first.next_profile, 0x7800_2266);
        // Time may change between the two real producer calls. Once present,
        // the retained profile decides the returned seed rather than that time.
        let second = resolve(0xdead_beef, Some(first.next_profile));
        assert_eq!(second.seed, 0x7800_2266);
        assert_eq!(second.next_profile, 0xcc98_8579);
        assert_eq!(second.frontend_state, 0xc7a1_ddf6);
        assert_ne!(second.seed, second.next_profile);
        let continuation = resolve(1, Some(second.next_profile));
        assert_eq!(continuation.seed, 0xcc98_8579);
        assert_eq!(continuation.next_profile, 0xa182_e4a6);
        let following = resolve(u32::MAX, Some(continuation.next_profile));
        assert_eq!(following.seed, 0xa182_e4a6);
        assert_eq!(following.next_profile, 0x6aae_7339);
    }
}
