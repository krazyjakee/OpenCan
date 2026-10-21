//! Versioned original search limits, not a host performance knob.
//! A host may pause between committed visits. It must not select a partial
//! best plan, spend a different RNG prefix or Skip because wall time expired.

pub const CPU_NAVIGATION_CANDIDATES: usize = 128;
pub const CPU_PATH_BYTES: usize = 8192;
pub const CPU_VISITED_POINTS: usize = 4096;
pub const CPU_ACTIVE_TRAILS: usize = 256;
pub const CPU_GROUP_ATTEMPTS: usize = 4;
pub const CPU_TELEPORT_ATTEMPTS: usize = 50;

/// This identity is part of normal CPU Setup/replay identity. There is no
/// configurable time budget or lower-quality fallback in the original policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuSearchPolicy;

impl CpuSearchPolicy {
    pub const VERSION: u32 = 1;

    /// Last two words specify committed-visit suspension and rejection of
    /// wall-clock truncation. A different policy requires a different identity.
    pub const fn identity_words(self) -> [u32; 9] {
        [
            Self::VERSION,
            CPU_NAVIGATION_CANDIDATES as u32,
            CPU_PATH_BYTES as u32,
            CPU_VISITED_POINTS as u32,
            CPU_ACTIVE_TRAILS as u32,
            CPU_GROUP_ATTEMPTS as u32,
            CPU_TELEPORT_ATTEMPTS as u32,
            1,
            0,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_search_policy_has_fixed_capacities_and_no_wall_clock_fallback() {
        assert_eq!(
            CpuSearchPolicy.identity_words(),
            [1, 128, 8192, 4096, 256, 4, 50, 1, 0]
        );
    }
}
