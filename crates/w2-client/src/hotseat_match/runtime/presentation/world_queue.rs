//! One normal draw admission union. Task traversal and mutable physical depth
//! are separate retained owners; clipping never changes the pointer permutation.
mod fuse_text;
mod packets;
mod paint;

mod projectile_indicators;
mod root_prefix;
use super::*;
use crate::hotseat_match::engine::{DrawTaskVisit, common_registry::RegistryEntity};
use crate::hotseat_match::runtime::presentation::environment::{EnvironmentScene, SceneDraw};
pub(super) use packets::actor_lines;
use packets::append_actor_packets;
pub(super) use paint::{paint_grave, paint_overlay};
pub(super) use root_prefix::Marker as RootMarker;
use w2_sim::ground_step::GroundPosition;

pub(super) enum Draw {
    Root(RootMarker),
    PreAction {
        raw_team: u32,
    },
    Replay(crate::desktop::match_ui::ReplaySubmission),
    Scene(SceneDraw),
    World(WorldFrameDraw),
    Line(Vec<GroundPosition>),
    Sprite {
        position: GroundPosition,
        resource: u32,
        phase: u32,
    },
    Girder {
        position: GroundPosition,
        variant: i32,
    },
    HealthNotice {
        slot: usize,
        position: GroundPosition,
    },
    Label {
        slot: usize,
        role: LabelRole,
        selector: u8,
        position: GroundPosition,
    },
    MovingText {
        bitmap: WorldBitmap,
        position: GroundPosition,
        selector: u8,
        bytes: [u8; 16],
    },
    Text {
        position: GroundPosition,
        selector: u8,
        bytes: Vec<u8>,
    },
    /// A body's remaining fuse; it follows its owner's painted motion.
    Fuse {
        position: GroundPosition,
        selector: u8,
        bytes: Vec<u8>,
    },
}

/// Typed mode-zero tag2 packet. The native uninitialised second-depth word
/// is absent; the cache recipient is its checked scene identity, not an ABI
/// pointer. Crop/source words and flags retain every supplied bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WorldBitmap {
    order: u32,
    position: [i32; 3],
    cache: (u16, u64),
    source: [u32; 4],
    flags: u32,
}
impl WorldBitmap {
    const fn new(
        order: u32,
        position: [i32; 3],
        cache: (u16, u64),
        source: [u32; 4],
        flags: u32,
    ) -> Self {
        Self {
            order,
            position: [
                position[0] & !0xffff,
                position[1] & !0xffff,
                position[2] & !0xffff,
            ],
            cache,
            source,
            flags,
        }
    }
    pub(super) fn cache(self) -> (u16, u64) {
        self.cache
    }
    fn point(self) -> GroundPosition {
        GroundPosition::new(self.position[0], self.position[1])
    }
}

#[derive(Clone, Copy)]
pub(super) enum LabelRole {
    Name,
    Health,
}

pub(super) struct Submission {
    pub order: u32,
    /// Presentation identity only; neither native packet words nor sort keys.
    pub owner: Option<RegistryEntity>,
    pub draw: Draw,
}

/// The original pointer list and downward65536-byte record arena have
/// independent admission guards. A rejected record consumes neither budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AdmissionBudget {
    count: usize,
    remaining: usize,
}
impl Default for AdmissionBudget {
    fn default() -> Self {
        Self {
            count: 0,
            remaining: 65536,
        }
    }
}
impl AdmissionBudget {
    fn admit(&mut self, bytes: usize) -> bool {
        if self.count >= 1024 {
            return false;
        }
        let Some(remaining) = self.remaining.checked_sub(bytes) else {
            return false;
        };
        self.remaining = remaining;
        self.count += 1;
        true
    }
}

/// A fuse follows its body's painted motion, as the body sprite does.
pub(super) fn fuse_owner(owner: Option<RegistryEntity>, draw: &Draw) -> Option<RegistryEntity> {
    match (owner, draw) {
        (Some(owner @ RegistryEntity::Projectile { .. }), Draw::Fuse { .. }) => Some(owner),
        _ => None,
    }
}

fn record_bytes(draw: &Draw) -> Option<usize> {
    match draw {
        Draw::Root(_) | Draw::PreAction { .. } => Some(40),
        Draw::Replay(_) => Some(24),
        Draw::Scene(draw) => Some(draw.record_bytes()),
        Draw::World(_) | Draw::Sprite { .. } => Some(36),
        //45cd50 forwards the projected tag7 writer40ee60: three words per
        //point, including the implicit zero depth of this normal2D profile.
        Draw::Line(points) => points.len().checked_mul(12)?.checked_add(32),
        Draw::Girder { .. }
        | Draw::HealthNotice { .. }
        | Draw::Label { .. }
        | Draw::MovingText { .. }
        | Draw::Text { .. }
        | Draw::Fuse { .. } => Some(52),
    }
}

fn retain_arena_admissions(submissions: &mut Vec<Submission>) {
    let mut budget = AdmissionBudget::default();
    //Admission precedes the one common CRT permutation. Clipped/invisible
    //records retain their exact cost; later small records may still fit after
    //an oversized line was rejected, just as the original downward writer.
    submissions.retain_mut(|packet| {
        match &mut packet.draw {
            Draw::Girder { position, .. }
            | Draw::HealthNotice { position, .. }
            | Draw::Label { position, .. }
            | Draw::Text { position, .. }
            | Draw::Fuse { position, .. } => {
                position.x &= !0xffff;
                position.y &= !0xffff;
            }
            _ => {}
        }
        record_bytes(&packet.draw).is_some_and(|bytes| budget.admit(bytes))
    });
}

///The root recipient submits these pointers BEFORE child traversal. Their
///presence affects the CRT's equal-key permutation even when the separate
///supported HUD painter owns the visible host control outside this world.
///All observations must come from the retained native recipient owners.
pub(super) struct RootDrawState<'a> {
    pub clock: crate::desktop::match_ui::ClockState,
    pub caption_phase: u32,
    pub team_rows: &'a [u32],
    pub replay: &'a [crate::desktop::match_ui::ReplaySubmission],
    pub team_draw: Option<&'a super::team_draw::TeamDraw>,
}

pub(super) fn prepare_with_root(
    core: &MatchCore,
    scene: &EnvironmentScene,
    outer_counter: u32,
    label_detail: u8,
    root: RootDrawState<'_>,
) -> Result<Vec<Submission>, String> {
    let team_draw = root.team_draw;
    let mut submissions = root_submissions(core, root)?;
    submissions.extend(children(
        core,
        scene,
        outer_counter,
        label_detail,
        team_draw,
    )?);
    retain_arena_admissions(&mut submissions);
    EnvironmentScene::sort_submissions(&mut submissions, |packet| packet.order);
    Ok(submissions)
}

fn root_submissions(core: &MatchCore, root: RootDrawState<'_>) -> Result<Vec<Submission>, String> {
    let mut submissions = root_prefix::before_replay(
        root.clock,
        core.configuration.hide_time,
        Some(root.caption_phase),
    )?
    .into_iter()
    .map(|packet| Submission {
        owner: None,
        order: packet.order,
        draw: Draw::Root(packet.marker),
    })
    .collect::<Vec<_>>();
    for &packet in root.replay {
        crate::desktop::match_ui::ReplayOverlay::validate_submission(
            &core.resources.match_ui_art,
            packet,
        )?;
        submissions.push(Submission {
            owner: None,
            order: packet.order,
            draw: Draw::Replay(packet),
        });
    }
    submissions.extend(
        root_prefix::after_replay(root.team_rows)?
            .into_iter()
            .map(|packet| Submission {
                owner: None,
                order: packet.order,
                draw: Draw::Root(packet.marker),
            }),
    );
    Ok(submissions)
}

fn append_pre_action(
    core: &MatchCore,
    raw_team: u32,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    let (remaining_a8, _) = core.pre_action_banner_observation(raw_team)?;
    if remaining_a8 != 0 {
        submissions.push(Submission {
            owner: None,
            order: 0,
            draw: Draw::PreAction { raw_team },
        });
    }
    Ok(())
}

///Optional scene failure retains the SAME root/team prefix and ONE CRT sort.
///Do not append to an already-sorted fallback: equal-key permutation depends
///on the actual original pointer count and task admission order.
pub(super) fn prepare_projectile_fallback_with_root(
    core: &MatchCore,
    root: RootDrawState<'_>,
) -> Result<Vec<Submission>, String> {
    let team_draw = root.team_draw;
    let mut submissions = root_submissions(core, root)?;
    submissions.extend(fallback_children_with_team(core, team_draw)?);
    retain_arena_admissions(&mut submissions);
    EnvironmentScene::sort_submissions(&mut submissions, |packet| packet.order);
    Ok(submissions)
}

/// Common task7 is independent of optional theme/background preparation.
/// Both complete and terrain-only painters consume these same committed records.
fn append_common_sprites(
    core: &MatchCore,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    for record in core.common_sprite_records() {
        let words = record.presentation_words();
        if words[3] != 0 {
            return Err("The common sprite packet has an unsupported draw word.".to_owned());
        }
        submissions.push(Submission {
            owner: None,
            order: words[0] as u32,
            draw: Draw::Sprite {
                position: GroundPosition::new(words[1], words[2]),
                resource: words[4] as u32,
                phase: words[5] as u32,
            },
        });
    }
    Ok(())
}

fn moving_text(core: &MatchCore, slot: u16, order: u64) -> Result<Option<Submission>, String> {
    let child = core
        .environment_scene_tasks()
        .slots
        .get(usize::from(slot))
        .and_then(Option::as_ref)
        .filter(|child| child.order == order)
        .ok_or("The moving-text draw has a stale committed identity.")?;
    if let crate::hotseat_match::engine::environment_rules::SceneTaskKind::MovingText {
        text,
        selector,
        rank,
    } = child.kind
    {
        let bytes = &text[..text
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(text.len())];
        let initial_height = core
            .resources
            .match_ui_art
            .clock_font(23)
            .map_or(0, |font| font.height_for_byte(b' '))
            + 1;
        let limit_height = if initial_height == 0 {
            9
        } else {
            initial_height
        };
        //45b8d0 returns the crop after its border-width and one-pixel additions,
        //clamped to the same48/initial23 cache. Missing optional font data keeps
        //the pre-existing readable fallback and cannot borrow another face.
        let extent = core
            .resources
            .team_label_styles
            .style(selector)
            .and_then(|style| style.bitmap().layout(bytes, [0, 0]).ok())
            .map_or([48, limit_height], |run| {
                [
                    run.width.wrapping_add(9).min(48),
                    run.height.wrapping_add(1).min(limit_height),
                ]
            });
        let bitmap = WorldBitmap::new(
            0x120001_u32.wrapping_add(rank),
            [child.words[0], child.words[1], 0],
            (slot, order),
            [0, 0, extent[0] as u32, extent[1] as u32],
            0,
        );
        return Ok(Some(Submission {
            owner: None,
            order: bitmap.order,
            draw: Draw::MovingText {
                bitmap,
                position: bitmap.point(),
                selector,
                bytes: text,
            },
        }));
    }
    Ok(None)
}

pub(super) fn fallback_children_with_team(
    core: &MatchCore,
    team_draw: Option<&super::team_draw::TeamDraw>,
) -> Result<Vec<Submission>, String> {
    let visits = core.draw_task_visits()?;
    validate_task_visits(core, &visits)?;
    let mut submissions = Vec::new();
    for visit in visits {
        match visit {
            DrawTaskVisit::SceneRoot => {}
            DrawTaskVisit::TeamPrefix { raw_team } => {
                if let Some(draw) = team_draw {
                    draw.append_world(core, raw_team, &mut submissions);
                }
                append_pre_action(core, raw_team, &mut submissions)?
            }
            DrawTaskVisit::CommonSprites => append_common_sprites(core, &mut submissions)?,
            DrawTaskVisit::Entity(identity) => {
                submissions.extend(
                    prepare_world_submissions(core, core.common_registry(), [identity])?
                        .into_iter()
                        .map(|packet| Submission {
                            owner: Some(identity),
                            order: packet.order,
                            draw: Draw::World(packet.draw),
                        }),
                );
                fuse_text::append(core, identity, &mut submissions)?;
                projectile_indicators::append(core, identity, &mut submissions)?;
            }
            DrawTaskVisit::SceneChild { slot, order } => {
                if let Some(packet) = moving_text(core, slot, order)? {
                    submissions.push(packet);
                    continue;
                }
                let child = core
                    .environment_scene_tasks()
                    .slots
                    .get(usize::from(slot))
                    .and_then(Option::as_ref)
                    .filter(|child| child.order == order)
                    .ok_or("The fallback scene child has a stale committed identity.")?;
                let packet = child.draw_packet();
                submissions.push(Submission {
                    owner: None,
                    order: packet[1],
                    draw: Draw::Sprite {
                        position: GroundPosition::new(packet[3] as i32, packet[4] as i32),
                        resource: packet[7],
                        phase: packet[8],
                    },
                });
            }
        }
    }
    Ok(submissions)
}

fn children(
    core: &MatchCore,
    scene: &EnvironmentScene,
    outer_counter: u32,
    label_detail: u8,
    team_draw: Option<&super::team_draw::TeamDraw>,
) -> Result<Vec<Submission>, String> {
    let visits = core.draw_task_visits()?;
    validate_task_visits(core, &visits)?;
    let mut submissions = Vec::new();
    for visit in visits {
        match visit {
            DrawTaskVisit::TeamPrefix { raw_team } => {
                if let Some(draw) = team_draw {
                    draw.append_world(core, raw_team, &mut submissions);
                }
                append_pre_action(core, raw_team, &mut submissions)?
            }
            DrawTaskVisit::CommonSprites => {
                append_common_sprites(core, &mut submissions)?;
            }
            DrawTaskVisit::SceneRoot => {
                submissions.extend(scene.root_admissions().iter().map(|packet| Submission {
                    owner: None,
                    order: packet.order,
                    draw: Draw::Scene(packet.draw),
                }))
            }
            DrawTaskVisit::SceneChild { slot, order } => {
                if let Some(packet) = moving_text(core, slot, order)? {
                    submissions.push(packet);
                    continue;
                }
                let packet = scene.child_admission(usize::from(slot), order)?;
                submissions.push(Submission {
                    owner: None,
                    order: packet.order,
                    draw: Draw::Scene(packet.draw),
                });
            }
            DrawTaskVisit::Entity(identity) => {
                let packets = prepare_world_submissions(core, core.common_registry(), [identity])?;
                submissions.extend(packets.into_iter().map(|packet| Submission {
                    owner: Some(identity),
                    order: packet.order,
                    draw: Draw::World(packet.draw),
                }));
                fuse_text::append(core, identity, &mut submissions)?;
                projectile_indicators::append(core, identity, &mut submissions)?;
                if let RegistryEntity::Actor { slot } = identity {
                    let first = submissions.len();
                    append_actor_packets(
                        core,
                        Some(scene),
                        usize::from(slot),
                        outer_counter,
                        label_detail,
                        &mut submissions,
                    )?;
                    for packet in &mut submissions[first..] {
                        packet.owner = Some(identity);
                    }
                }
            }
        }
    }
    Ok(submissions)
}
///A complete queue must visit every committed owner exactly once. Checking
///only the retained tree's existing entries would miss an unregistered live
///constructor and silently omit its pixels. This preflight diagnoses that
///boundary before sorting or painting; it never constructs a fallback tree.
fn validate_task_visits(core: &MatchCore, visits: &[DrawTaskVisit]) -> Result<(), String> {
    let mut actors = vec![false; core.movement().actors().len()];
    let mut projectiles = vec![false; core.projectiles().len()];
    let mut graves = vec![false; core.graves().len()];
    //A slot passes only while its live child has the visited order, so one
    //seen flag per slot identifies the (slot, order) pair.
    let mut scene_children = vec![false; core.environment_scene_tasks().slots.len()];
    let mut scene_child_count = 0;
    let mut scene_root = false;
    let mut common_sprites = false;
    let mut teams = [false; w2_sim::hotseat_match::MAX_TEAMS];
    for visit in visits {
        if let DrawTaskVisit::Entity(identity) = *visit
            && core.common_registry().rank(identity).is_some() != physical_identity(core, identity)?
        {
            return Err("The draw owner and common physical registration disagree.".to_owned());
        }
        let seen = match *visit {
            DrawTaskVisit::TeamPrefix { raw_team } => {
                let index = raw_team
                    .checked_sub(1)
                    .filter(|&index| (index as usize) < core.configuration.teams.len())
                    .ok_or("A draw TEAM prefix has no registered recipient.")?
                    as usize;
                Some(&mut teams[index])
            }
            DrawTaskVisit::SceneRoot => Some(&mut scene_root),
            DrawTaskVisit::CommonSprites => Some(&mut common_sprites),
            DrawTaskVisit::SceneChild { slot, order } => {
                if core
                    .environment_scene_tasks()
                    .slots
                    .get(usize::from(slot))
                    .and_then(Option::as_ref)
                    .is_none_or(|child| child.order != order)
                    || scene_children[usize::from(slot)]
                {
                    return Err("The scene task visit is stale or duplicated.".to_owned());
                }
                scene_children[usize::from(slot)] = true;
                scene_child_count += 1;
                None
            }
            DrawTaskVisit::Entity(RegistryEntity::Actor { slot }) => {
                actors.get_mut(usize::from(slot))
            }
            DrawTaskVisit::Entity(RegistryEntity::Projectile { slot, .. }) => {
                projectiles.get_mut(usize::from(slot))
            }
            DrawTaskVisit::Entity(RegistryEntity::Grave { slot, .. }) => {
                graves.get_mut(usize::from(slot))
            }
        };
        if let Some(seen) = seen {
            if *seen {
                return Err("The normal draw task identity was visited twice.".to_owned());
            }
            *seen = true;
        } else if matches!(visit, DrawTaskVisit::Entity(_)) {
            return Err("The normal draw task identity is outside its owner pool.".to_owned());
        }
    }
    let complete = scene_root
        && common_sprites
        && teams[..core.configuration.teams.len()]
            .iter()
            .all(|&seen| seen)
        && actors
            .iter()
            .zip(core.movement().actors())
            .all(|(&seen, actor)| seen == actor.is_some())
        && projectiles
            .iter()
            .zip(core.projectiles().iter())
            .all(|(&seen, body)| seen == body.is_some())
        && graves
            .iter()
            .zip(core.graves())
            .all(|(&seen, grave)| seen == grave.is_some())
        && scene_child_count
            == core
                .environment_scene_tasks()
                .slots
                .iter()
                .flatten()
                .count();
    if !complete {
        return Err("The normal task traversal omits a committed draw owner.".to_owned());
    }
    for entry in core.common_registry().physical_entries() {
        if !physical_identity(core, entry.entity)? {
            return Err("A nonphysical draw owner has a common registry ID.".to_owned());
        }
    }
    Ok(())
}

fn physical_identity(core: &MatchCore, identity: RegistryEntity) -> Result<bool, String> {
    match identity {
        RegistryEntity::Actor { slot } => core
            .movement()
            .actors()
            .get(usize::from(slot))
            .and_then(Option::as_ref)
            .map(|_| true)
            .ok_or_else(|| "The actor draw identity is no longer live.".to_owned()),
        RegistryEntity::Projectile { slot, order } => core
            .projectiles()
            .get(usize::from(slot))
            .and_then(Option::as_ref)
            .filter(|entry| entry.order == order)
            .map(|entry| {
                entry.flame.is_none()
                    && entry.fire_spark.is_none()
                    && entry.common_debris.is_none()
                    && entry.strike_carrier.is_none()
                    && entry.dragon_ball.is_none()
            })
            .ok_or_else(|| "The projectile draw identity is no longer live.".to_owned()),
        RegistryEntity::Grave { slot, order } => core
            .graves()
            .get(usize::from(slot))
            .and_then(Option::as_ref)
            .filter(|_| order == 0)
            .map(|_| true)
            .ok_or_else(|| "The grave draw identity is no longer live.".to_owned()),
    }
}
