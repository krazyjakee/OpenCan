//!41c5d0's narrow-name labels through the SAME45c470 rings and42e packets.
//!The caller performs its actual power30 blast before this helper and its
//!obituary1138 draw afterward. No audio/terrain/debris or second registry lives
//!here; checked normal roster names bound the supplied borrowed byte slice.

use super::{CommonExplosion, TerrainBurstError, emit_blast_rings};
use crate::fire_hazards::FireWorld;
use crate::ground_step::GroundPosition;

///Emit each label's six113c ring draws, then its complete42e packet before
///moving to the next label. Refused registry insertion must preserve whatever
///draws/requests already occurred in the caller's staged transaction.
pub fn emit_death_labels<W: FireWorld>(
    name: &[u8],
    position: GroundPosition,
    world: &mut W,
    mut retain_explosion: impl FnMut(&mut W, CommonExplosion) -> Result<(), W::Error>,
) -> Result<usize, TerrainBurstError<W::Error>> {
    let length = name
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(name.len());
    let span = length / 12 + 1;
    let labels = span * 2 + 1;
    for index in 0..labels {
        let offset = (index as i32)
            .wrapping_sub(span as i32)
            .wrapping_mul(0x180000);
        let label_position = GroundPosition::new(
            position.x.wrapping_add(offset),
            position.y.wrapping_sub(0x210000),
        );
        let burst = emit_blast_rings(1, 5, label_position, world)?;
        //The literal effect1 branch always constructs this typed42e packet.
        if let Some(explosion) = burst.explosion {
            retain_explosion(world, explosion).map_err(TerrainBurstError::World)?;
        }
    }
    Ok(labels)
}
