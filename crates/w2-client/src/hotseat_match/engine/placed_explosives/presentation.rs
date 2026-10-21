//! Readonly selected452480/436830 draw packets. Fuses and angular phase are
//! committed inputs; drawing never advances state, a counter, physics or RNG.
use super::{PlacedBodyProfile, PlacedFamily, PlacedSettings};
use w2_sim::{hotseat_match::BallisticBody, placed_explosives::MineState};

///The same live physical rank supplies the original registry+a90 word. Mine
///flashing uses its signed fuse144, not a viewport frame or shared tick clock.
///Static resolution belongs to the prepared resource owner: Water SPR records
///are never aliases for their animated Gfx source IDs or bytes.
pub(in crate::hotseat_match) fn placed_render_words(
    settings: &PlacedSettings,
    body: &BallisticBody,
    mine: Option<&MineState>,
    packet_fuse_ms: i32,
    physical_rank: u32,
    resolve_static: impl FnOnce(u32) -> Result<u32, String>,
) -> Result<[i32; 6], String> {
    let wet = body.wet_word != 0;
    let touching = body.guard_ec != 0;
    let (order, resource, phase) = match (settings.family, settings.body, mine) {
        (PlacedFamily::DeployableMine, PlacedBodyProfile::Mine(_), Some(state)) => {
            //452aa9: wrapped SHL2, signed IDIV1000, then test low bit.
            // Reduce flashing (#101) shows the steady triggered sprite.
            let flash = state.triggered != 0
                && ((state.fuse_ms.wrapping_shl(2) / 1000) & 1) != 0
                && !crate::comfort_flag::flashing_reduced();
            let resource = if flash { 0x1d5 } else { 0x1d6 };
            let resource = if wet || touching {
                resolve_static(resource)?
            } else {
                resource
            };
            //Mine452afb zeros phase ONLY when wet. Touching can select a
            //static resource while retaining the actual104/body+d4 phase.
            let phase = if wet { 0 } else { body.angular_phase };
            let layer = if state.triggered == 0 {
                0xf0001_u32
            } else {
                0x80001_u32
            };
            (
                layer.wrapping_add(physical_rank.wrapping_mul(2)),
                resource,
                phase,
            )
        }
        (
            family @ (PlacedFamily::Dynamite | PlacedFamily::HolyGrenade),
            PlacedBodyProfile::Shared(profile),
            None,
        ) if profile.body_mode == 3 => {
            //Accepted14-profile descriptors:17 +94/+98 =1ee/0;
            //34 =1e3/1.436b98 selects436a66 progress or436a98 actual104.
            let (resource, phase) = if family == PlacedFamily::Dynamite {
                let initial = if profile.ballistic.primary_fuse_ms == 0 {
                    packet_fuse_ms
                } else {
                    profile.ballistic.primary_fuse_ms
                };
                //436a78 narrows the shift BEFORE signed IDIV. A wide fixed
                //division would change wrapped inputs.42c6b0 clamps the
                //wrapped subtraction into0..ffff; zero/overflow is diagnostic.
                let elapsed = body
                    .primary_fuse_ms
                    .wrapping_shl(16)
                    .checked_div(initial)
                    .ok_or("The placed progress phase has an unavailable signed fuse division.")?;
                (0x1ee, 0x10000_i32.wrapping_sub(elapsed).clamp(0, 0xffff))
            } else {
                (0x1e3, body.angular_phase)
            };
            //436b46..69 common mode3 uses static/phase0 for EITHER query.
            let (resource, phase) = if wet || touching {
                (resolve_static(resource)?, 0)
            } else {
                (resource, phase)
            };
            (
                0x50001_u32.wrapping_add(physical_rank.wrapping_mul(2)),
                resource,
                phase,
            )
        }
        _ => {
            return Err(
                "The committed placed draw profile/state pairing is unsupported.".to_owned(),
            );
        }
    };
    Ok([
        order as i32,
        body.position.x,
        body.position.y,
        0,
        resource as i32,
        phase,
    ])
}
