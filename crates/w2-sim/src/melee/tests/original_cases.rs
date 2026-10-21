//! Synthetic inputs for the final bounded original contact comparison.
//! Host-side optional byte export lives in the owned client test module.
use super::*;

#[test]
fn original_instant_contact_fixture_covers_edges_facing_active_and_category_gates() {
    let mut rows = [[0_i32; 22]; 56];
    let mut count = 0;
    for id in [MeleeId::Prod, MeleeId::BaseballBat] {
        for facing in [-1, 1] {
            let position = [100 << 16, 200 << 16];
            let (damage, strength, angle, offset, width, height) = if id == MeleeId::Prod {
                (7, 5, 22, 6, 12, 12)
            } else {
                (30, 120, 0, 26, 26, 30)
            };
            let direction = [facing * 46340, 46340];
            let spec = if id == MeleeId::Prod {
                ProdProfile {
                    damage,
                    strength,
                    angle_degrees: angle,
                }
                .contact(position, facing)
                .unwrap()
            } else {
                BatProfile { damage, strength }
                    .contact(position, facing, direction)
                    .unwrap()
            };
            let cx = (100 + facing * offset) << 16;
            let cy = 200 << 16;
            for (x, y, category, active, same) in [
                (cx, cy, 9, false, false),
                (cx + (width << 16) - 1, cy, 9, false, false),
                (cx + (width << 16), cy, 9, false, false),
                (cx - (width << 16), cy, 9, false, false),
                (cx, cy + (height << 16) - 1, 9, false, false),
                (cx, cy + (height << 16), 9, false, false),
                (cx, cy, 9, true, false),
                (cx, cy, 9, false, true),
                (cx, cy, 10, false, false),
                (cx, cy, 13, false, false),
                (cx, cy, 14, false, false),
                (cx, cy, 18, false, false),
                (cx, cy, 23, false, false),
                (cx, cy, 41, false, false),
            ] {
                let candidate = ContactCandidate {
                    entity: if same { 0 } else { 1 },
                    category,
                    position: [x, y],
                    filtered: active,
                };
                let hit = spec.hit_for(0, candidate);
                let payload = hit.map(ContactHit::words).unwrap_or([0; 6]);
                rows[count] = [
                    id.raw() as i32,
                    damage,
                    strength,
                    angle,
                    position[0],
                    position[1],
                    facing,
                    direction[0],
                    direction[1],
                    x,
                    y,
                    i32::from(category),
                    i32::from(active),
                    i32::from(same),
                    i32::from(hit.is_some()),
                    0,
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                ];
                count += 1;
            }
        }
    }
    assert_eq!(count, rows.len());
    assert!(rows.iter().any(|row| row[14] == 1));
    assert!(rows.iter().any(|row| row[14] == 0));
}
