//! Common committed-body packets. Registry identity, phase updates,
//! constructor limits and shared RNG belong to their existing normal owners.
use crate::hotseat_match::engine::air_strikes::{StrikeRenderCache, StrikeVisual};
use w2_sim::air_strikes::StrikeSpriteState;
use w2_sim::cluster_weapons::common_primary_trail;
use w2_sim::hotseat_match::BallisticBody;

/// Selected normal1/5 primary metadata, not a replacement physics profile.
/// This is the same visual contract consumed by the retained common cache.
/// No label, row position or WEP stock value is used as a resource identity.
pub(in crate::hotseat_match) fn body_visual(physical: u32) -> Result<StrikeVisual, String> {
    let (sprite, sprite_kind) = match physical {
        1 => (0x1d7, 2),
        5 => (0x1e2, 1),
        _ => return Err("The common body visual requires physical weapon1 or5.".to_owned()),
    };
    let (trail, extra_sprite, trail_lifetime_percent) = common_primary_trail(physical)
        .ok_or("The common body has no checked primary trail metadata.")?;
    Ok(StrikeVisual {
        footprint_selector: 3,
        sprite,
        sprite_kind,
        extra_sprite,
        trail_lifetime_percent,
        trail,
    })
}

/// Exact selected404130 conversion; high caller flags remain unchanged.
/// A missing prepared Water handle must be diagnosed by Start, never replaced
/// with animated Gfx bytes or a code-drawn common projectile marker.
pub(in crate::hotseat_match) fn static_resource(resource: u32) -> Result<u32, String> {
    let selected = match resource & 0xffff {
        0x1d7 => 0x221,
        0x1e2 => 0x22a,
        other => return Err(format!("Unsupported common static resource {other:#x}.")),
    };
    Ok((resource & 0xffff0000) | selected)
}

///436830 submits50001+2*actual registry rank. The existing complete queue
///supplies that exact draw order unchanged; this leaf does not reconstruct it.
///The caller passes the existing appearance key and full immutable launch packet.
///Kinds1/2 use angular/velocity phase. An initially stationary kind2 retains
///its proved436210 packet seed, then the SAME existing cache retains its last
///drawn direction. Wet/E8 display conversion never changes that retained phase.
pub(in crate::hotseat_match) fn body_render_words(
    cache: &mut StrikeRenderCache,
    physical: u32,
    appearance: u64,
    packet: [u32; 11],
    body: &BallisticBody,
    draw_order: u32,
) -> Result<[i32; 6], String> {
    let visual = body_visual(physical)?;
    cache
        .render_words_with_static(
            appearance,
            visual,
            StrikeSpriteState::new(packet),
            body,
            draw_order,
            static_resource,
        )
        .map(|words| words.map(|word| word as i32))
}
