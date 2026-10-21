use super::*;
use crate::ground_step::GroundPosition;

fn ray() -> FirearmRay {
    FirearmRay {
        origin: GroundPosition::new(0x8000, 0x8000),
        direction: MotionVelocity { x: 65536, y: 0 },
        range_pixels: 100,
        collision_mask: 0xffffffff,
    }
}

fn candidate(slot: usize, category: u32, x: i32, y: i32) -> FirearmCandidate {
    FirearmCandidate {
        physical_slot: slot,
        category,
        position: GroundPosition { x, y },
    }
}

#[test]
fn candidate_test_has_strict_forward_width_and_range_guards_and_skips_the_shooter() {
    let ray = ray();
    assert_eq!(
        contact_distance(ray, 0, [candidate(0, 9, 20 << 16, 0)]),
        None
    );
    assert_eq!(
        contact_distance(ray, 0, [candidate(1, 9, 10 << 16, 0)]),
        None
    );
    assert_eq!(
        contact_distance(ray, 0, [candidate(1, 9, (10 << 16) + 1, 0)]),
        Some(10)
    );
    assert_eq!(
        contact_distance(ray, 0, [candidate(1, 9, 20 << 16, 16 << 16)]),
        None
    );
    assert_eq!(
        contact_distance(ray, 0, [candidate(1, 9, 20 << 16, (16 << 16) - 1)]),
        Some(20)
    );
    assert_eq!(
        contact_distance(ray, 0, [candidate(1, 13, 20 << 16, 8 << 16)]),
        None
    );
    assert_eq!(
        contact_distance(ray, 0, [candidate(1, 13, 20 << 16, (8 << 16) - 1)]),
        Some(20)
    );
    assert_eq!(
        contact_distance(ray, 0, [candidate(1, 9, 100 << 16, 0)]),
        None
    );
}

#[test]
fn category_exclusions_and_nearest_projection_do_not_become_first_registry_hit() {
    assert_eq!(
        contact_distance(
            ray(),
            0,
            [
                candidate(1, 18, 11 << 16, 0),
                candidate(2, 21, 12 << 16, 0),
                candidate(3, 22, 13 << 16, 0),
                candidate(9, 9, 80 << 16, 0),
                candidate(10, 10, 30 << 16, 0),
                candidate(11, 9, 40 << 16, 0),
            ]
        ),
        Some(30)
    );
}

#[test]
fn terrain_tests_origin_first_excludes_endpoint_and_observes_signed_pixel_steps() {
    let mut visited = [(0, 0); 4];
    let mut count = 0;
    let ray = FirearmRay {
        range_pixels: 4,
        direction: MotionVelocity::new(-0x8000, 0x8000),
        ..ray()
    };
    let result = terrain_distance(ray, |x, y| {
        visited[count] = (x, y);
        count += 1;
        Ok::<_, ()>(false)
    });
    assert_eq!(result, Ok(None));
    assert_eq!(visited, [(0, 0), (-1, 0), (-1, 1), (-2, 1)]);
    assert_eq!(terrain_distance(ray, |_, _| Ok::<_, ()>(true)), Ok(Some(0)));
    assert_eq!(
        terrain_distance(
            FirearmRay {
                collision_mask: 0,
                ..ray
            },
            |_, _| -> Result<bool, ()> { panic!("terrain bit disabled") }
        ),
        Ok(None)
    );
}

#[test]
fn area_damage_uses_its_own_rectangle_falloff_and_keeps_zero_damage_contacts() {
    let contact = FirearmContact {
        position: GroundPosition { x: 0, y: 0 },
        half_extent: 16 << 16,
        damage: 5,
        impulse: MotionVelocity { x: 123, y: -456 },
    };
    assert_eq!(area_damage(contact, candidate(1, 9, 0, 0)), Some(5));
    assert_eq!(
        area_damage(contact, candidate(1, 9, 4 << 16, 3 << 16)),
        Some(5)
    );
    assert_eq!(
        area_damage(contact, candidate(1, 9, 4 << 16, 4 << 16)),
        Some(4)
    );
    assert_eq!(
        area_damage(contact, candidate(1, 9, 15 << 16, 15 << 16)),
        Some(0)
    );
    assert_eq!(area_damage(contact, candidate(1, 9, 16 << 16, 0)), None);
    assert_eq!(area_damage(contact, candidate(1, 18, 0, 0)), None);
}
