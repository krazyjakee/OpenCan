//! Actual59 projections over the shared projectile animation state. Resource
//! numbers are initializer/404130 facts; archive names require their separate
//! checked registration records. Drawing cannot advance a body or RNG.
use super::super::{MatchProjectile, air_strikes::StrikeVisual};
use w2_sim::cluster_weapons::ClusterTrailProfile;

/// 42cde0's Ming Vase primary and fragment trail rates (dry, wet).
const MING_TRAIL: ClusterTrailProfile = ClusterTrailProfile {
    dry_rate: 0,
    wet_rate: 50,
};

pub(in crate::hotseat_match) fn projectile_visual(
    physical: u32,
    entry: &MatchProjectile,
) -> Option<StrikeVisual> {
    //The caller chooses this only for physical38/48. packet8 is the same
    //435b40 primary/secondary selector, never a new entity identity.
    let secondary = entry.packet[8] != 0;
    if physical == 48 {
        return Some(StrikeVisual {
            footprint_selector: 3,
            sprite: 472,
            sprite_kind: if entry.homing.is_some_and(|h| h.initialized) {
                2
            } else {
                1
            },
            extra_sprite: 0,
            trail_lifetime_percent: 0,
            trail: ClusterTrailProfile {
                dry_rate: 0,
                wet_rate: 0,
            },
        });
    }
    if physical != 38 {
        return None;
    }
    Some(StrikeVisual {
        footprint_selector: 3,
        sprite: if secondary {
            496 + (entry.packet[8] - 1) % 3
        } else {
            495
        },
        sprite_kind: if secondary { 5 } else { 0 },
        extra_sprite: if secondary { 630 } else { 629 },
        trail_lifetime_percent: 100,
        //42efb9/42f0f0 store dry rate0 (ebx) at +a0 and +154; the100 beside
        //them is the +a4/+158 lifetime. Only the submerged trail emits.
        trail: MING_TRAIL,
    })
}

pub(in crate::hotseat_match) fn static_resource(resource: u32) -> Result<u32, String> {
    let mapped = match resource & 0xffff {
        472 => 0x222,
        495 => 0x237,
        496 => 0x238,
        497 => 0x239,
        498 => 0x23a,
        other => {
            return Err(format!(
                "The special static resource {other:#x} is unsupported."
            ));
        }
    };
    Ok((resource & 0xffff0000) | mapped)
}

pub(in crate::hotseat_match) fn render_words(
    cache: &mut super::super::air_strikes::StrikeRenderCache,
    physical: u32,
    entry: &MatchProjectile,
    order: u32,
) -> Result<[u32; 6], String> {
    let visual = projectile_visual(physical, entry)
        .ok_or("The committed special visual has no physical profile.")?;
    let state = entry
        .strike_sprite
        .ok_or("The committed special has no retained sprite state.")?;
    //435b40 copies94/98 to the ordinary branch; mode2's e0/e4
    //branch is selected by138, the existing steering initialized latch.
    if physical == 38 && entry.packet[8] == 0 {
        let initial = if entry.body.profile.primary_fuse_ms == 0 {
            entry.packet[10] as i32
        } else {
            entry.body.profile.primary_fuse_ms
        };
        let fraction = entry
            .body
            .primary_fuse_ms
            .wrapping_shl(16)
            .checked_div(initial)
            .ok_or("Ming Vase progress has an unavailable signed fuse division.")?;
        let mut resource = 495;
        let mut phase = 0x10000_i32.wrapping_sub(fraction).clamp(0, 0xffff);
        if entry.body.wet_word != 0 || entry.body.guard_ec != 0 {
            resource = static_resource(resource)?;
            phase = 0;
        }
        return Ok([
            order,
            entry.body.position.x as u32,
            entry.body.position.y as u32,
            0,
            resource,
            phase as u32,
        ]);
    }
    cache.render_words_with_static(
        entry.order,
        visual,
        state,
        &entry.body,
        order,
        static_resource,
    )
}

#[cfg(test)]
mod tests {
    use super::MING_TRAIL;
    use w2_sim::cluster_weapons::ClusterTrailState;
    use w2_sim::ground_step::GroundPosition;
    use w2_sim::random::GameRandomStreams;

    #[test]
    fn dry_ming_vase_emits_no_trail_or_draws_and_submerged_one_keeps_bubbles() {
        let mut random = GameRandomStreams::new(7);
        let untouched = random;
        let mut state = ClusterTrailState::default();
        let mut emitted = 0;
        for _ in 0..100 {
            state
                .advance_with(MING_TRAIL, true, &mut random, |_| {
                    emitted += 1;
                    Ok::<_, ()>(())
                })
                .unwrap();
        }
        assert_eq!((emitted, random), (0, untouched));
        for _ in 0..4 {
            state
                .advance_with(MING_TRAIL, false, &mut random, |emission| {
                    assert!(emission.bubble_words(GroundPosition::new(0, 0)).is_some());
                    emitted += 1;
                    Ok::<_, ()>(())
                })
                .unwrap();
        }
        assert_eq!(emitted, 1);
    }
}
