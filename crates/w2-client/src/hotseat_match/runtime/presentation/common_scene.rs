//! Common committed-body packets. Registry identity, phase updates,
//! constructor limits and shared RNG belong to their existing normal owners.
use crate::hotseat_match::engine::air_strikes::{StrikeRenderCache, StrikeVisual};
use w2_sim::air_strikes::StrikeSpriteState;
use w2_sim::cluster_weapons::{ClusterTrailProfile, common_trail};
use w2_sim::hotseat_match::BallisticBody;

/// 42cde0's ordinary-body sprite words: +94 sprite and +98 kind for the
/// primary, +148 sprite for a child (whose kind is the copied primary +98).
/// Super Banana keeps the Banana sprite for both; sbanana.spr is not used.
const BODY_ART: &[(u32, (u32, u32), Option<u32>)] = &[
    (1, (0x1d7, 2), None),
    (2, (0x1dd, 1), None),
    (3, (0x1e6, 2), Some(0x1e8)),
    (4, (0x1ce, 3), None),
    (5, (0x1e2, 1), None),
    (6, (0x1e7, 1), Some(0x1e8)),
    (7, (0x1eb, 1), Some(0x1eb)),
    (8, (0x1e9, 1), Some(0x1ea)),
    (33, (0x1eb, 1), Some(0x1eb)),
    (37, (0x1ed, 1), None),
];

/// Whether `physical`'s ordinary bodies draw through [`body_render_words`].
pub(in crate::hotseat_match) fn has_body_art(physical: u32) -> bool {
    BODY_ART.iter().any(|(id, ..)| *id == physical)
}

/// Selected ordinary-body metadata, not a replacement physics profile.
/// This is the same visual contract consumed by the retained common cache.
/// No label, row position or WEP stock value is used as a resource identity.
pub(in crate::hotseat_match) fn body_visual(
    physical: u32,
    child: bool,
) -> Result<StrikeVisual, String> {
    let &(_, (primary, sprite_kind), secondary) = BODY_ART
        .iter()
        .find(|(id, ..)| *id == physical)
        .ok_or_else(|| format!("Weapon {physical} has no ordinary body art."))?;
    let sprite = if child {
        secondary.ok_or_else(|| format!("Weapon {physical} has no child body art."))?
    } else {
        primary
    };
    // Trail metadata is owned by the event step; a missing trail draws nothing.
    let (trail, extra_sprite, trail_lifetime_percent) = common_trail(physical, child).unwrap_or((
        ClusterTrailProfile {
            dry_rate: 0,
            wet_rate: 0,
        },
        0,
        0,
    ));
    Ok(StrikeVisual {
        footprint_selector: 3,
        sprite,
        sprite_kind,
        extra_sprite,
        trail_lifetime_percent,
        trail,
    })
}

/// Exact selected404130 conversion for the ordinary body rows; high caller
/// flags remain unchanged. 0x1ea has no Water row and keeps its Gfx record.
/// A missing prepared Water handle must be diagnosed by Start, never replaced
/// with animated Gfx bytes or a code-drawn common projectile marker.
pub(in crate::hotseat_match) fn static_resource(resource: u32) -> Result<u32, String> {
    let selected = match resource & 0xffff {
        low @ 0x1ce..=0x1d1 => low + 0x4d,
        0x1d7 => 0x221,
        0x1dd => 0x225,
        0x1e2 => 0x22a,
        0x1e6 => 0x22e,
        0x1e7 => 0x22f,
        0x1e8 => 0x230,
        0x1e9 => 0x231,
        0x1ea => 0x1ea,
        0x1eb => 0x233,
        0x1ed => 0x235,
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
///Kind3 (the pigeon) advances its flap once per accepted `frame`.
pub(in crate::hotseat_match) fn body_render_words(
    cache: &mut StrikeRenderCache,
    physical: u32,
    appearance: u64,
    packet: [u32; 11],
    body: &BallisticBody,
    draw_order: u32,
    frame: u32,
) -> Result<[i32; 6], String> {
    let visual = body_visual(physical, packet[8] != 0)?;
    let state = StrikeSpriteState::new(packet);
    let words = if visual.sprite_kind == 3 {
        cache.render_flapping_words(
            appearance,
            visual,
            state,
            body,
            draw_order,
            frame,
            static_resource,
        )
    } else {
        cache.render_words_with_static(appearance, visual, state, body, draw_order, static_resource)
    };
    words.map(|words| words.map(|word| word as i32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use w2_sim::hotseat_match::BallisticProfile;

    fn body(vx: i32) -> BallisticBody {
        let profile = BallisticProfile {
            force_velocity_percent: 100,
            force_wind_percent: 0,
            force_random_percent: 0,
            force_gravity_percent: 100,
            bounce_percent: 0,
            friction_percent: 0,
            collision_mask: 0,
            impact_detonation_mask: 0,
            primary_fuse_ms: 0,
            secondary_fuse_ms: 0,
            late_fuse_notice: false,
        };
        let mut body = BallisticBody::new([0; 11], profile, 0);
        body.velocity.x = vx;
        body
    }

    #[test]
    fn ordinary_bodies_use_the_descriptor_sprites() {
        let sprite = |physical, child| {
            body_visual(physical, child).map(|visual| (visual.sprite, visual.sprite_kind))
        };
        assert_eq!(sprite(1, false), Ok((0x1d7, 2)));
        assert_eq!(sprite(2, false), Ok((0x1dd, 1)));
        assert_eq!(sprite(3, false), Ok((0x1e6, 2)));
        // Mortar's child copies the primary kind2.
        assert_eq!(sprite(3, true), Ok((0x1e8, 2)));
        assert_eq!(sprite(4, false), Ok((0x1ce, 3)));
        assert_eq!(sprite(6, false), Ok((0x1e7, 1)));
        assert_eq!(sprite(6, true), Ok((0x1e8, 1)));
        assert_eq!(sprite(7, true), Ok((0x1eb, 1)));
        assert_eq!(sprite(8, true), Ok((0x1ea, 1)));
        assert_eq!(sprite(33, false), Ok((0x1eb, 1)));
        assert_eq!(sprite(37, false), Ok((0x1ed, 1)));
        assert!(sprite(5, true).is_err());
        assert!(!has_body_art(38) && !has_body_art(9) && has_body_art(6));
        assert_eq!(static_resource(0x4_01e7), Ok(0x4_022f));
        assert_eq!(static_resource(0x1d0), Ok(0x21d));
        assert_eq!(static_resource(0x1ea), Ok(0x1ea));
        assert!(static_resource(0x1ec).is_err());
    }

    #[test]
    fn pigeon_rows_follow_speed_and_flap_once_per_frame() {
        let mut cache = StrikeRenderCache::default();
        let packet = [0; 11];
        let words = |cache: &mut StrikeRenderCache, vx, frame| {
            body_render_words(cache, 4, 7, packet, &body(vx), 1, frame).unwrap()
        };
        // Seed phase0, one visit: 0 + |vx|/100 + 0xccc.
        let first = words(&mut cache, 0x10000, 10);
        assert_eq!(first[4], 0x1ce);
        assert_eq!(first[5], 0x10000 / 100 + 0xccc);
        // Drawing the same frame again does not advance the flap.
        assert_eq!(words(&mut cache, 0x10000, 10), first);
        // Faster and leftward: row3 (clamped), mirrored, two more visits.
        let fast = words(&mut cache, -0x9_0000, 12);
        assert_eq!(fast[4], (0x1ce + 3) | 0x40000);
        assert_eq!(fast[5], first[5] + 2 * (0x9_0000 / 100 + 0xccc));
        // Wet: the static row at phase0, still mirrored.
        let mut wet = body(-0x2_0000);
        wet.wet_word = 1;
        let shown = body_render_words(&mut cache, 4, 7, packet, &wet, 1, 13).unwrap();
        assert_eq!(shown[4], (0x21b + 1) | 0x40000);
        assert_eq!(shown[5], 0);
    }
}
