//! Selected ordinary blast-mask mutation from45b1b0 →417040 →416c90.

use crate::ground_step::GroundPosition;
use crate::raster::{RasterError, draw_mono_disc};
use crate::terrain::MonoMaskMut;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraterShape {
    pub bank: u8,
    pub radius: i32,
}

/// Original bank selection clamps power to0..100, truncates15*power/100,
/// then uses the4173a0 radius94*bank/15+6. This is separate from damage range.
pub const fn crater_shape(power: i32) -> CraterShape {
    let bounded = if power < 0 {
        0
    } else if power > 100 {
        100
    } else {
        power
    };
    let bank = bounded * 15 / 100;
    CraterShape {
        bank: bank as u8,
        radius: 94 * bank / 15 + 6,
    }
}

/// Clear the actual mono collision plane through401b17's AND-NOT operation.
/// Presentation soil/ring composition and backup storage have separate owners.
/// Ordinary power below75 needs exactly one filled-bank application; higher
/// powers additionally apply the original4021bd composition before clearing.
pub fn clear_ordinary_crater(
    terrain: &mut MonoMaskMut<'_>,
    origin: GroundPosition,
    power: i32,
) -> Result<CraterShape, CraterError> {
    if power >= 75 {
        return Err(CraterError::AdditionalComposition);
    }
    let shape = crater_shape(power);
    draw_mono_disc(terrain, origin.x >> 16, origin.y >> 16, shape.radius, 0)
        .map_err(CraterError::Raster)?;
    Ok(shape)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraterError {
    AdditionalComposition,
    Raster(RasterError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::MaskLayout;

    #[test]
    fn ordinary_fifty_power_selects_bank_seven_radius_forty_nine() {
        assert_eq!(
            crater_shape(50),
            CraterShape {
                bank: 7,
                radius: 49
            }
        );
        assert_eq!(crater_shape(-1), CraterShape { bank: 0, radius: 6 });
        assert_eq!(
            crater_shape(200),
            CraterShape {
                bank: 15,
                radius: 100
            }
        );
        assert_eq!(crater_shape(6).bank, 0);
        assert_eq!(crater_shape(7).bank, 1);
    }

    #[test]
    fn crater_clears_collision_and_rejects_unimplemented_composition_before_writes() {
        let layout = MaskLayout::packed(128, 128).unwrap();
        let mut rows = [0xff; 2048];
        let mut terrain = MonoMaskMut::new(layout, &mut rows).unwrap();
        let origin = GroundPosition::new(64 << 16, 64 << 16);
        clear_ordinary_crater(&mut terrain, origin, 50).unwrap();
        assert_eq!(terrain.get(64, 64), 0);
        assert_eq!(terrain.get(112, 64), 0);
        assert_eq!(terrain.get(113, 64), 1);
        assert_eq!(terrain.get(64, 113), 1);
        let saved = rows;
        assert_eq!(
            clear_ordinary_crater(
                &mut MonoMaskMut::new(layout, &mut rows).unwrap(),
                origin,
                75
            ),
            Err(CraterError::AdditionalComposition)
        );
        assert_eq!(rows, saved);
    }
}
