//! 436830 (4368a2..436936) draws a common body's remaining fuse in whole
//! seconds before the body itself. The body keeps descriptor bc at 32c as the
//! display limit; the text shows only while 0 < fuse(388) < limit and the
//! body is dry (virtual f4/40a900 returns the wet word f8).
use super::*;

/// 4368d1 formats `(fuse + 999) / 1000` through 403ca0. 4368e9 selects font
/// 9 (red) below 3000 ms, otherwise font 15 (white), for 45b8a0.
pub(super) fn label(fuse_ms: i32, limit_ms: i32, wet: bool) -> Option<(u8, Vec<u8>)> {
    if fuse_ms == 0 || limit_ms <= fuse_ms || wet {
        return None;
    }
    let seconds = fuse_ms.wrapping_add(999) / 1000;
    let selector = if fuse_ms < 3000 { 9 } else { 15 };
    Some((selector, (seconds as u32).to_string().into_bytes()))
}

/// Descriptor bc as 42cde0 initializes it; GAME settings never override it.
/// Grenade, Cluster Bomb, Banana Bomb, Homing Cluster, Dynamite and Ming Vase
/// use 5000; Super Banana and Holy Grenade use 3000; every other primary is
/// zero. A secondary body copies its block's 170, which is zero for every
/// descriptor, and a strike payload's cc is zero too. Animals keep the copied
/// word in their own state, where a random-fuse remote clears it (43854c).
fn limit(core: &MatchCore, entry: &crate::hotseat_match::engine::MatchProjectile) -> i32 {
    if let Some(animal) = entry.animal {
        return animal.control_word_bc;
    }
    if entry.packet[8] != 0 || entry.strike_payload {
        return 0;
    }
    match core
        .configuration
        .weapons
        .get(entry.weapon)
        .map(|weapon| weapon.id.value())
    {
        Some(5..=8 | 17 | 38) => 5000,
        Some(33 | 34) => 3000,
        _ => 0,
    }
}

pub(super) fn append(
    core: &MatchCore,
    identity: RegistryEntity,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    let RegistryEntity::Projectile { slot, order } = identity else {
        return Ok(());
    };
    let entry = core
        .projectiles()
        .get(usize::from(slot))
        .and_then(Option::as_ref)
        .filter(|entry| entry.order == order)
        .ok_or("The fuse text has a stale task identity.")?;
    // These have their own draw recipients, not the 435b40 common body.
    if entry.world.is_some()
        || entry.mine.is_some()
        || entry.flame.is_some()
        || entry.fire_spark.is_some()
        || entry.dragon_ball.is_some()
        || entry.common_debris.is_some()
        || entry.strike_carrier.is_some()
    {
        return Ok(());
    }
    let Some((selector, bytes)) = label(
        entry.body.primary_fuse_ms,
        limit(core, entry),
        entry.body.wet_word != 0,
    ) else {
        return Ok(());
    };
    let rank = core
        .common_registry()
        .rank(identity)
        .ok_or("The fuse text has no physical registry rank.")?;
    // 436936 places the text 8 pixels up and left of the body (virtual 5c)
    // one key below the body's 50001+2*rank.
    submissions.push(Submission {
        owner: Some(identity),
        order: 0x50000_u32.wrapping_add(rank.wrapping_mul(2)),
        draw: Draw::Fuse {
            position: GroundPosition::new(
                entry.body.position.x.wrapping_sub(8 << 16),
                entry.body.position.y.wrapping_sub(8 << 16),
            ),
            selector,
            bytes,
        },
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotseat_match::engine::common_registry::RegistryEntity;

    /// A thrown grenade queues its fuse one key below its own body.
    #[test]
    fn a_live_grenade_queues_its_fuse_below_its_body() {
        let mut core = MatchCore::new(crate::hotseat_match::tests::start());
        let weapon = core
            .configuration
            .weapons
            .iter()
            .position(|weapon| weapon.id.value() == 5)
            .expect("synthetic grenade");
        let position = core.movement().actors()[0]
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .position;
        let above = position.y.wrapping_sub(60 << 16);
        let slot = core
            .launch(
                weapon,
                [
                    1,
                    1,
                    position.x as u32,
                    above as u32,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    2500,
                ],
            )
            .unwrap();
        core.advance(&[]).unwrap();
        let entry = core.projectiles()[slot].unwrap();
        assert_eq!(entry.body.primary_fuse_ms, 2480);
        let identity = RegistryEntity::Projectile {
            slot: slot as u16,
            order: entry.order,
        };
        let rank = core.common_registry().rank(identity).unwrap();
        let mut submissions = Vec::new();
        append(&core, identity, &mut submissions).unwrap();
        let [submission] = submissions.as_slice() else {
            panic!("one fuse text, got {}", submissions.len());
        };
        assert_eq!(submission.order, 0x50000 + 2 * rank);
        let Draw::Fuse {
            position,
            selector,
            bytes,
        } = &submission.draw
        else {
            panic!("fuse text draw");
        };
        assert_eq!((*selector, bytes.as_slice()), (9, b"3".as_slice()));
        assert_eq!(
            [position.x, position.y],
            [
                entry.body.position.x - (8 << 16),
                entry.body.position.y - (8 << 16)
            ]
        );
    }

    #[test]
    fn fuse_text_shows_whole_seconds_below_the_limit_and_turns_red_under_three() {
        for (fuse, limit, wet, expected) in [
            // A 5 s fuse starts at the 5000 limit and is hidden until it runs.
            (5000, 5000, false, None),
            (4980, 5000, false, Some((15, "5"))),
            (3001, 5000, false, Some((15, "4"))),
            (3000, 5000, false, Some((15, "3"))),
            (2999, 5000, false, Some((9, "3"))),
            (20, 5000, false, Some((9, "1"))),
            (0, 5000, false, None),
            (2980, 3000, false, Some((9, "3"))),
            (2000, 5000, true, None),
            (2000, 0, false, None),
        ] {
            assert_eq!(
                label(fuse, limit, wet),
                expected.map(|(selector, text)| (selector, text.as_bytes().to_vec())),
                "fuse {fuse} limit {limit} wet {wet}"
            );
        }
    }
}
