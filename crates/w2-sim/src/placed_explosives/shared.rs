//! The shared437cc0 timer branch, including Holy's stopped-only second fuse.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedFusePolicy {
    /// Full descriptor+c8 word. Zero allows a moving secondary countdown;
    /// nonzero waits for the original physical virtual+f0 to report inactive.
    pub secondary_requires_stop: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuseAdvance {
    pub primary_ms: i32,
    pub secondary_ms: i32,
    /// Expiry is requested only on a later visit that begins with both zero.
    pub request_detonation: bool,
    pub primary_visited: bool,
    pub secondary_visited: bool,
}

/// One dry/wet timer decision after the common physical update and random
/// perturbation. Notice/sound draws, boundary removal and blast dispatch remain
/// with the existing body event owner and consume no random numbers here.
pub fn advance_shared_fuses(
    primary_ms: i32,
    secondary_ms: i32,
    wet: bool,
    physically_active: bool,
    policy: SharedFusePolicy,
) -> FuseAdvance {
    let mut result = FuseAdvance {
        primary_ms,
        secondary_ms,
        request_detonation: false,
        primary_visited: false,
        secondary_visited: false,
    };
    if wet {
        return result;
    }
    if primary_ms != 0 {
        result.primary_ms = primary_ms.wrapping_sub(20).max(0);
        result.primary_visited = true;
    } else if secondary_ms != 0 {
        if policy.secondary_requires_stop == 0 || !physically_active {
            result.secondary_ms = secondary_ms.wrapping_sub(20).max(0);
            result.secondary_visited = true;
        }
    } else {
        result.request_detonation = true;
    }
    result
}
