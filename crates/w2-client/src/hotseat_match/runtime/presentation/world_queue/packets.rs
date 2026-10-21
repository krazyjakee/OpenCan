//! Actor, off-world, fraction and aim packet builders for the world queue.
use super::*;

pub(super) fn append_actor_packets(
    core: &MatchCore,
    scene: Option<&EnvironmentScene>,
    slot: usize,
    outer_counter: u32,
    label_detail: u8,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    let actor = core
        .movement()
        .actors()
        .get(slot)
        .and_then(Option::as_ref)
        .ok_or("The admitted actor identity is no longer live.")?;
    let identity = RegistryEntity::Actor { slot: slot as u8 };
    let rank = core
        .common_registry()
        .rank(identity)
        .ok_or("The actor overlay has no common rank.")?;
    let words = actor.words();
    let position = words.body.contact.landing.position;
    //41ad44 calls41a460 before421ba0 and before the f4/f8 early return.
    if let Some(health) = actor.health().filter(|health| health.word_17c != 0) {
        let progress = w2_sim::fixed_word::fixed_mul(health.word_178 as i32, 0x20000);
        let rise = progress.min(0x10000).wrapping_mul(55);
        submissions.push(Submission {
            owner: None,
            order: 0xb0103_u32.wrapping_add(rank.wrapping_mul(4)),
            draw: Draw::HealthNotice {
                slot,
                position: GroundPosition::new(
                    position.x,
                    position.y.wrapping_sub(42 << 16).wrapping_sub(rise),
                ),
            },
        });
    }
    let rope = core.controls.rope[slot].snapshot(actor);
    if rope.word_22c != 0 {
        let direction = w2_sim::mobility_tools::constraint::constraint_coefficients(rope.word_238);
        let tip = GroundPosition {
            x: position
                .x
                .wrapping_add(direction.sine.wrapping_mul(rope.word_230)),
            y: position
                .y
                .wrapping_add(direction.cosine.wrapping_mul(rope.word_230)),
        };
        //421ba0 admits the polyline BEFORE the RopeTip sprite. Both pointers
        //participate even if the final viewport rejects their visible pixels.
        submissions.push(Submission {
            owner: None,
            order: 0xc0000,
            draw: Draw::Line(vec![position, tip]),
        });
        submissions.push(Submission {
            owner: None,
            order: 0x40000,
            draw: Draw::Sprite {
                position: tip,
                resource: 0x1db,
                phase: 0x8000_i32.wrapping_sub(rope.word_238) as u32,
            },
        });
    }
    if words.body.word_f8 != 0 {
        return Ok(());
    }
    //The actual304/2fc fractions share the normal actor state owner. Every
    //eligible label/aim/cursor pointer is admitted before the common sort.
    append_off_world_packets(core, slot, rank, submissions)?;
    let status = append_actor_fraction_packets(
        core,
        scene,
        slot,
        rank,
        actor_fractions(core, slot)?,
        outer_counter,
        label_detail,
        submissions,
    )?;
    if words.body.contact.landing.entry.word_104 != 0 {
        let constraint = actor.constraint();
        if words.body.contact.landing.entry.word_130 == 0
            || !(1..=256).contains(&constraint.count_114)
        {
            return Err(
                "The attached actor draw has no bounded active constraint storage.".to_owned(),
            );
        }
        let anchor = constraint.anchor_108;
        submissions.push(Submission {
            owner: None,
            order: 0xbffff,
            draw: Draw::Sprite {
                position: anchor,
                resource: 0x1da,
                phase: constraint.segments_130[0]
                    .angle_delta_4
                    .wrapping_add(0x8100) as u32,
            },
        });
        let mut points = Vec::with_capacity(constraint.count_114 as usize + 1);
        let mut point = anchor;
        let mut phase = 0_i32;
        for segment in &constraint.segments_130[..constraint.count_114 as usize] {
            points.push(point);
            phase = phase.wrapping_add(segment.angle_delta_4);
            let direction = w2_sim::mobility_tools::constraint::constraint_coefficients(phase);
            point.x = point.x.wrapping_add(direction.sine.wrapping_mul(8));
            point.y = point.y.wrapping_sub(direction.cosine.wrapping_mul(8));
        }
        points.push(position);
        submissions.push(Submission {
            owner: None,
            order: 0xc0000,
            draw: Draw::Line(points),
        });
    }
    if let Some(status) = status {
        submissions.push(status);
    }
    Ok(())
}

/// Read the same admitted tether geometry for the two committed histories.
/// No submission is inserted, sorted or painted by this observation.
pub(in crate::hotseat_match::runtime::presentation) fn actor_lines(
    core: &MatchCore,
    slot: usize,
) -> Result<Vec<Vec<GroundPosition>>, String> {
    let mut packets = Vec::new();
    append_actor_packets(core, None, slot, 0, 0, &mut packets)?;
    let mut lines: Vec<_> = packets
        .into_iter()
        .filter_map(|packet| match packet.draw {
            Draw::Line(points) => Some(points),
            _ => None,
        })
        .collect();
    let actor = core.movement().actors()[slot]
        .as_ref()
        .ok_or("Missing tether actor.")?;
    if let Some(line) = crate::hotseat_match::engine::ninja_rope::presentation::rope_line(
        actor,
        &core.controls.rope[slot],
    )? {
        lines.push(line.points().to_vec());
    }
    Ok(lines)
}

pub(super) fn append_off_world_packets(
    core: &MatchCore,
    slot: usize,
    rank: u32,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    use w2_sim::{
        hotseat_match::{normalize_vector, vector_phase},
        motion_step::MotionVelocity,
    };
    let actor = core.movement().actors()[slot]
        .as_ref()
        .ok_or("The off-world draw actor is absent.")?;
    let body = actor.words().body;
    let position = body.contact.landing.position;
    let [left, right, top] = EnvironmentScene::world_bounds(core);
    if position.x >= left.wrapping_sub(16 << 16)
        && position.x <= right.wrapping_add(16 << 16)
        && position.y >= top.wrapping_sub(16 << 16)
    {
        return Ok(());
    }
    let indicator = GroundPosition {
        x: position
            .x
            .max(left.wrapping_add(48 << 16))
            .min(right.wrapping_sub(48 << 16)),
        y: position.y.max(top.wrapping_add(48 << 16)),
    };
    let velocity = MotionVelocity::new(
        body.contact.landing.velocity_x,
        body.contact.landing.entry.velocity_y,
    );
    //Complete41a0c0: letB beESP after its four saved registers.40a640
    //writes onlyB+0x10/0x14 and40a660 onlyB+0x20/0x24; rank=B+0x28.
    //The zero-vector branch41a1a6 readsB+0x18 without an earlier store or
    //address escape. This is an original undefined domain, not a missing
    //camera angle. Keep it explicit; never derive an angle from screen pan.
    let phase = vector_phase(velocity.x, velocity.y.wrapping_neg())
        .map(|phase| 0x8000_i32.wrapping_sub(i32::from(phase)) as u32)
        .ok_or_else(|| format!(
            "Original stationary off-world arrow is undefined (actor{slot}, position={position:?}, map bounds={:?}, velocity=0).",
            [left, right, top]
        ))?;
    submissions.push(Submission {
        owner: None,
        order: 0xb0001_u32.wrapping_add(rank.wrapping_mul(4)),
        draw: Draw::Sprite {
            position: indicator,
            resource: body.contact.landing.entry.word_134.wrapping_add(0x267),
            phase,
        },
    });
    let distance = normalize_vector(MotionVelocity::new(
        position.x.wrapping_sub(indicator.x),
        position.y.wrapping_sub(indicator.y),
    ))
    .map_or(0, |normal| (normal.magnitude as i32 >> 16) / 10);
    let direction = normalize_vector(velocity)
        .ok_or("The off-world text has no defined velocity direction.")?
        .direction;
    submissions.push(Submission {
        owner: None,
        order: 0xb0000_u32.wrapping_add(rank.wrapping_mul(4)),
        draw: Draw::Text {
            position: GroundPosition::new(
                indicator.x.wrapping_sub(direction.x.wrapping_mul(32)),
                indicator.y.wrapping_sub(direction.y.wrapping_mul(32)),
            ),
            selector: 15,
            bytes: distance.to_string().into_bytes(),
        },
    });
    Ok(())
}

fn actor_fractions(core: &MatchCore, slot: usize) -> Result<[i32; 2], String> {
    let state = core
        .controls
        .actor_draw
        .get(slot)
        .ok_or("The actor draw slot is outside the normal owner.")?;
    Ok([state.label_304, state.cursor_2fc])
}

#[allow(clippy::too_many_arguments)]
fn append_actor_fraction_packets(
    core: &MatchCore,
    scene: Option<&EnvironmentScene>,
    slot: usize,
    rank: u32,
    [label_fraction, cursor_fraction]: [i32; 2],
    outer_counter: u32,
    label_detail: u8,
    submissions: &mut Vec<Submission>,
) -> Result<Option<Submission>, String> {
    use w2_sim::fixed_word::fixed_mul;
    let actor = core.movement().actors()[slot]
        .as_ref()
        .ok_or("The admitted label actor is absent.")?;
    let words = actor.words();
    let entry = words.body.contact.landing.entry;
    let position = words.body.contact.landing.position;
    //41a31c and41ae0a both read shared9dd8, independently of268 work.
    let clock = outer_counter as i32;
    //426430 starts8fb4 at0. The proved three visual modes are a retained
    //view preference, independent of gameplay/Core. Apply omission before
    //the common sort, just as41a364/41a400 omit their original pointers.
    let label_state_8fb4 = i32::from(label_detail);
    if label_fraction != 0 {
        let context_1150 = actor
            .health()
            .ok_or("The label actor has no health context.")?
            .context_1150;
        let team_index = entry
            .word_134
            .checked_sub(1)
            .filter(|&team| (team as usize) < core.controls.surrendered.len())
            .ok_or("The label actor has no normal physical team.")?
            as usize;
        let selector = if words.control.word_13c != 0
            && actor.tools().word_140 == 0
            && ((clock / 25) & 1) != 0
        {
            15
        } else {
            entry.word_134 + 8
        };
        let selector = u8::try_from(selector)
            .map_err(|_| "The label font selector is outside the original byte domain.")?;
        let y =
            fixed_mul(position.y.wrapping_add(0x1800000), label_fraction).wrapping_sub(0x1800000);
        if label_state_8fb4 < 1 && core.controls.surrendered[team_index] == 0 {
            submissions.push(Submission {
                owner: None,
                order: 0xb0101_u32.wrapping_add(rank.wrapping_mul(4)),
                draw: Draw::Label {
                    slot,
                    role: LabelRole::Name,
                    selector,
                    position: GroundPosition {
                        x: position.x,
                        y: y.wrapping_sub(if context_1150 != 0 {
                            25 << 16
                        } else {
                            42 << 16
                        }),
                    },
                },
            });
        }
        if label_state_8fb4 < 2 && context_1150 == 0 {
            submissions.push(Submission {
                owner: None,
                order: 0xb0100_u32.wrapping_add(rank.wrapping_mul(4)),
                draw: Draw::Label {
                    slot,
                    role: LabelRole::Health,
                    selector,
                    position: GroundPosition::new(position.x, y.wrapping_sub(25 << 16)),
                },
            });
        }
    }
    // Tether-only observations pass no scene; they never read aim packets.
    let words = scene.map_or_else(
        || {
            crate::hotseat_match::runtime::presentation::environment::AimShadow::default()
                .words(core, slot)
        },
        |scene| scene.aim_words(core, slot),
    );
    append_aim_packets(core, words, slot, submissions)?;
    if cursor_fraction != 0 {
        let y = fixed_mul(position.y.wrapping_add(0x1800000), cursor_fraction)
            .wrapping_sub(0x1800000)
            .wrapping_sub(80 << 16);
        submissions.push(Submission {
            owner: None,
            order: 0x30000,
            draw: Draw::Sprite {
                position: GroundPosition { x: position.x, y },
                resource: entry.word_134.wrapping_add(0x261),
                phase: (clock.wrapping_shl(16) / 50) as u32,
            },
        });
    }
    //418880 initializes thoughtcloud1b4=0. Only3fb/3fc change that state;
    //neither request has a producer in the supported ordinary command set.
    //Do not allocate another status clock or invent a Nuclear/poison alias.
    Ok(None)
}

///4247e0: the team crosshair and, while charging, the power dots. The aim
///words come from the canonical owner where it keeps them, and otherwise from
///the presentation shadow of 420060/424330 (#184).
fn append_aim_packets(
    core: &MatchCore,
    words: crate::hotseat_match::runtime::presentation::environment::AimWords,
    slot: usize,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    use w2_sim::fixed_word::fixed_mul;
    if !core.controls.selection_present[slot] || words.style == 0 {
        return Ok(());
    }
    let actor = core.movement().actors()[slot]
        .as_ref()
        .ok_or("The admitted aim actor is absent.")?;
    let body = actor.words().body;
    let mode = body.contact.landing.entry.word_8c;
    if mode != 0x67 && actor.tools().roster_f00 == 0 {
        return Ok(());
    }
    let aim = words.aim;
    let phase = if (body.contact.word_1a0 as i32) < 0 {
        0x20000_i32.wrapping_sub(aim)
    } else {
        aim
    };
    let direction = w2_sim::mobility_tools::constraint::constraint_coefficients(phase / 2);
    let position = body.contact.landing.position;
    let anchor = GroundPosition::new(
        position.x.wrapping_add(direction.sine.wrapping_mul(14)),
        position.y.wrapping_add(direction.cosine.wrapping_mul(14)),
    );
    let strength = words.extension;
    let distance = strength.wrapping_mul(80);
    let dx = fixed_mul(direction.sine, distance);
    let dy = fixed_mul(direction.cosine, distance);
    if strength != 0 {
        let resource = body
            .contact
            .landing
            .entry
            .word_134
            .wrapping_add(0x25b)
            .wrapping_add(if (body.contact.word_1a0 as i32) < 0 {
                0
            } else {
                0x40000
            });
        submissions.push(Submission {
            owner: None,
            order: 0x10000,
            draw: Draw::Sprite {
                position: GroundPosition::new(anchor.x.wrapping_add(dx), anchor.y.wrapping_add(dy)),
                resource,
                phase: aim.wrapping_add(0x10100_i32.wrapping_sub(strength).wrapping_mul(2)) as u32,
            },
        });
    }
    if mode == 0x68 {
        let charge = core.controls.shooting[slot].charge;
        let count = charge.wrapping_shl(4) >> 16;
        if count > 16 {
            return Err(
                "The committed charge exceeds the checked normal power-dot domain.".to_owned(),
            );
        }
        let fraction = charge & 0xfff;
        let mut phase = 0_i32;
        let mut distance = 0_i32;
        for ordinal in 1..=count {
            let factor = fraction.wrapping_add(distance / 16);
            submissions.push(Submission {
                owner: None,
                order: 0xa0000_u32.wrapping_add(ordinal as u32),
                draw: Draw::Sprite {
                    position: GroundPosition::new(
                        anchor.x.wrapping_add(fixed_mul(dx, factor)),
                        anchor.y.wrapping_add(fixed_mul(dy, factor)),
                    ),
                    resource: 0x25b,
                    phase: (phase / 16) as u32,
                },
            });
            phase = phase.wrapping_add(0x10000);
            distance = distance.wrapping_add(0x10ccc);
        }
    }
    Ok(())
}
