use crate::hotseat_match::crater_shape;

mod surface;
pub use surface::{ClusterCraterSurface, CraterSurfaceError};

/// Procedurally built4173a0 bank geometry. Filled and ring planes share this
/// allocation and center; the ring draws radius+5 then clears radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraterBank {
    pub index: u8,
    pub radius: i32,
    pub side: i32,
    pub center: i32,
}

impl CraterBank {
    fn new(index: u8) -> Self {
        let radius = 94 * i32::from(index) / 15 + 6;
        Self {
            index,
            radius,
            side: radius * 2 + 11,
            center: radius + 5,
        }
    }
}

/// Exact417040 bank selection. `extra` is applied first with4021bd; `primary`
/// then uses401b17 and its paired ring uses402044. Bank selection does not
/// alter blast damage power, impulse or the parent/child launch settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClusterCraterPlan {
    pub primary: CraterBank,
    pub extra: Option<CraterBank>,
}

impl ClusterCraterPlan {
    pub fn for_power(power: i32) -> Self {
        let bounded = power.clamp(0, 100);
        let primary = CraterBank::new(crater_shape(power).bank);
        let extra = (bounded >= 75).then(|| CraterBank::new((15 * bounded / 130) as u8));
        Self { primary, extra }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_power_selects_extra_bank_before_primary_without_clamping_damage() {
        for (power, primary, extra) in [
            (-1, 0, None),
            (0, 0, None),
            (74, 11, None),
            (75, 11, Some(8)),
            (87, 13, Some(10)),
            (99, 14, Some(11)),
            (100, 15, Some(11)),
            (200, 15, Some(11)),
            (255, 15, Some(11)),
        ] {
            let plan = ClusterCraterPlan::for_power(power);
            assert_eq!(plan.primary.index, primary);
            assert_eq!(plan.extra.map(|bank| bank.index), extra);
        }
    }

    #[test]
    fn extra_plane_is_centered_using_its_own_odd_allocation_size() {
        let plan = ClusterCraterPlan::for_power(75);
        let extra = plan.extra.unwrap();
        assert_eq!(
            plan.primary,
            CraterBank {
                index: 11,
                radius: 74,
                side: 159,
                center: 79
            }
        );
        assert_eq!(
            extra,
            CraterBank {
                index: 8,
                radius: 56,
                side: 123,
                center: 61
            }
        );
        assert_eq!(extra.side / 2, extra.center);
        assert_eq!(plan.primary.side / 2, plan.primary.center);
        assert_ne!(extra.center, plan.primary.center);
    }
}
