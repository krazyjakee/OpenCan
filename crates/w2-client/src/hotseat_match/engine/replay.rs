//! Versioned projection of the actual match owner. No game loop or inferred
//! native storage is introduced. Named ranges identify canonical differences.
mod cache;
mod configuration;
pub(in crate::hotseat_match) use cache::ProjectionCache;
mod movement;

use super::MatchCore;
use crate::StringErr;
use crate::hotseat_match::{CheckedHotseatSetup, MatchWeapon};
use sha2::{Digest, Sha256};
use w2_sim::hotseat_match::{BallisticProfile, ShotPhase, TurnOutcome, TurnPhase};
use w2_sim::terrain::MonoMask;

pub const SNAPSHOT_VERSION: u32 = 37;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectionField {
    pub name: String,
    pub offset: usize,
    pub length: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanonicalProjection {
    pub payload: Vec<u8>,
    pub fields: Vec<ProjectionField>,
}
impl CanonicalProjection {
    pub fn field_at(&self, offset: usize) -> Option<String> {
        self.fields
            .iter()
            .find(|field| offset >= field.offset && offset - field.offset < field.length)
            .map(|field| field.name.clone())
    }
}
pub(in crate::hotseat_match) struct Builder {
    pub projection: CanonicalProjection,
    track_fields: bool,
}
impl Builder {
    pub fn new() -> Self {
        Self {
            track_fields: true,
            projection: CanonicalProjection {
                payload: Vec::new(),
                fields: Vec::new(),
            },
        }
    }
    pub(in crate::hotseat_match) fn from_projection(
        projection: CanonicalProjection,
        track_fields: bool,
    ) -> Self {
        Self {
            projection,
            track_fields,
        }
    }
    pub(in crate::hotseat_match) fn payload_only() -> Self {
        let mut out = Self::new();
        out.track_fields = false;
        out
    }
    pub fn bytes_lazy(&mut self, name: impl FnOnce() -> String, value: &[u8]) {
        if self.track_fields {
            self.bytes(name(), value);
        } else {
            self.projection.payload.extend_from_slice(value);
        }
    }
    pub fn word_lazy(&mut self, name: impl FnOnce() -> String, value: u32) {
        self.bytes_lazy(name, &value.to_le_bytes());
    }
    pub fn wide_lazy(&mut self, name: impl FnOnce() -> String, value: u64) {
        self.bytes_lazy(name, &value.to_le_bytes());
    }
    pub fn flag_lazy(&mut self, name: impl FnOnce() -> String, value: bool) {
        self.bytes_lazy(name, &[u8::from(value)]);
    }
    pub fn bytes(&mut self, name: impl Into<String>, value: &[u8]) {
        if self.track_fields {
            self.projection.fields.push(ProjectionField {
                name: name.into(),
                offset: self.projection.payload.len(),
                length: value.len(),
            });
        }
        self.projection.payload.extend(value);
    }
    pub fn word(&mut self, name: impl Into<String>, value: u32) {
        self.bytes(name, &value.to_le_bytes());
    }
    pub fn wide(&mut self, name: impl Into<String>, value: u64) {
        self.bytes(name, &value.to_le_bytes());
    }
    pub fn flag(&mut self, name: impl Into<String>, value: bool) {
        self.bytes(name, &[u8::from(value)]);
    }
    pub fn mask(&mut self, name: &str, mask: MonoMask<'_>) {
        let layout = mask.layout();
        self.word_lazy(|| format!("{name}.width"), u32::from(layout.width()));
        self.word_lazy(|| format!("{name}.height"), u32::from(layout.height()));
        self.wide_lazy(|| format!("{name}.stride"), layout.stride() as u64);
        let clip = layout.clip();
        for (field, value) in [
            ("left", clip.left),
            ("top", clip.top),
            ("right", clip.right),
            ("bottom", clip.bottom),
        ] {
            self.word_lazy(|| format!("{name}.clip.{field}"), value as u32);
        }
        self.wide_lazy(|| format!("{name}.row_bytes"), mask.rows().len() as u64);
        self.bytes_lazy(|| format!("{name}.rows"), mask.rows());
    }
}

impl MatchCore {
    pub fn canonical_projection(&self) -> Result<CanonicalProjection, String> {
        self.project(None)
    }
    pub(in crate::hotseat_match) fn recording_projection(
        &self,
        cache: &ProjectionCache,
    ) -> Result<CanonicalProjection, String> {
        self.project(Some(cache))
    }
    fn project(&self, cache: Option<&ProjectionCache>) -> Result<CanonicalProjection, String> {
        // Deliberately exhaustive: adding retained match/control/projectile
        // authority must cause a compile-time projection review.
        let MatchCore {
            terrain_cache_revision: _, // Derived invalidation, no authority.
            acceptance: _,
            configuration: _,
            resources: _,
            movement: _,
            projectiles: _,
            round_statistics: _,
            common_registry: _,
            draw_tasks: _,
            turn: _,
            forced_draw: _,
            pending_sudden_death: _,
            pending_cheats: _,
            controls: _,
            active_elapsed_ms: _,
            common_audio: _,
            cpu: _,
            deaths: _,
            projectile_sequence: _,
            kamikaze_started: _,
            fire_state: _,
            focus_marker: _,
            strike_focus: _,
            mine_deck: _,
            registry_activity: _,
            world: _,
            environment_rules: _,
            sudden_death: _,
            environment_envelope: _,
            environment_health_bars: _,
            root_hud: _,
            environment_controller: _,
            environment_scene_tasks: _,
        } = self;
        let super::super::MatchControls {
            shooting: _,
            firearms: _,
            firearm_loop: _,
            melee: _,
            terrain_tools: _,
            girder_variant: _,
            tool_loop_words: _,
            tool_loop_volume: _,
            selected_weapons: _,
            selection_present: _,
            remembered_weapons: _,
            weapon_delays: _,
            inventory_team_turns: _,
            inventory_active_worms: _,
            inventory_team_weapons: _,
            inventory_physical_profiles: _,
            inventory_team_planning: _,
            manual_selection_locked: _,
            actor_draw: _,
            surrendered: _,
            homing_announced_9c: _,
            utility_accounting: _,
            inventory_started_at: _,
            inventory_retired_at: _,
            selected_quantity_16c: _,
            animal_actor: _,
            rope: _,
            mobility: _,
            ammunition: _,
            ammo_pending: _,
            targets: _,
            strike_direction: _,
            cheat_shared: _,
        } = self.controls;
        let mut out = if cache.is_some() {
            Builder::payload_only()
        } else {
            Builder::new()
        };
        if let Some(cache) = cache {
            out.projection.payload.reserve(cache.payload_capacity());
        }
        out.bytes("schema.magic", b"W2HS");
        out.word("schema.version", SNAPSHOT_VERSION);
        let cpu_words = self.cpu.canonical_words();
        out.word("cpu.word_count", cpu_words.len() as u32);
        for (index, word) in cpu_words.into_iter().enumerate() {
            out.word_lazy(|| format!("cpu.words[{index}]"), word);
        }
        let words = self.round_statistics.canonical_words();
        out.word("statistics.word_count", words.len() as u32);
        for (index, word) in words.into_iter().enumerate() {
            out.word_lazy(|| format!("statistics.words[{index}]"), word);
        }
        out.flag(
            "manual_selection.locked",
            self.controls.manual_selection_locked,
        );
        let task_words = self.draw_tasks.canonical_words();
        out.word("draw_tasks.word_count", task_words.len() as u32);
        for (index, word) in task_words.into_iter().enumerate() {
            out.word_lazy(|| format!("draw_tasks.words[{index}]"), word);
        }
        let registry_words = self.common_registry.canonical_words();
        out.word("common_registry.word_count", registry_words.len() as u32);
        for (index, word) in registry_words.into_iter().enumerate() {
            out.word_lazy(|| format!("common_registry.words[{index}]"), word);
        }
        for (slot, state) in self.controls.actor_draw.iter().enumerate() {
            for (word, value) in state.canonical_words().into_iter().enumerate() {
                out.word_lazy(
                    || format!("controls.actor_draw[{slot}].word[{word}]"),
                    value,
                );
            }
        }
        for (field, word) in [
            "water_start",
            "water_target",
            "water_progress",
            "water_coefficient",
            "environmental_progress",
            "environmental_value",
        ]
        .into_iter()
        .zip(self.environment_rules.words())
        {
            out.word_lazy(|| format!("environment.{field}"), word);
        }
        for (field, word) in ["round_ms", "transition_delay", "active", "water_pending"]
            .into_iter()
            .zip(self.sudden_death.words())
        {
            out.word_lazy(|| format!("sudden_death.{field}"), word);
        }
        for (field, word) in ["gain", "triangle"]
            .into_iter()
            .zip(self.environment_envelope.words())
        {
            out.word_lazy(|| format!("environment.envelope.{field}"), word);
        }
        out.word(
            "environment.health_bars.maximum",
            self.environment_health_bars.maximum as u32,
        );
        for (team, (&displayed, &target)) in self
            .environment_health_bars
            .displayed
            .iter()
            .zip(&self.environment_health_bars.targets)
            .enumerate()
        {
            out.word_lazy(
                || format!("environment.health_bars.displayed[{team}]"),
                displayed as u32,
            );
            out.word_lazy(
                || format!("environment.health_bars.target[{team}]"),
                target as u32,
            );
        }
        let root_hud_words = self.root_hud.canonical_words();
        out.word("root_hud.word_count", root_hud_words.len() as u32);
        for (index, word) in root_hud_words.into_iter().enumerate() {
            out.word_lazy(|| format!("root_hud.words[{index}]"), word);
        }
        for (field, word) in [
            "inactivity",
            "left_fixed",
            "top_fixed",
            "lower_fixed",
            "removal_y",
            "selection_mode",
        ]
        .into_iter()
        .zip(self.environment_controller.words())
        {
            out.word_lazy(|| format!("environment.controller.{field}"), word);
        }
        out.wide("profile", self.acceptance.profile.0);
        out.word("seed", self.acceptance.seed.value);
        out.seed_provenance(self.acceptance.seed.provenance);
        for (slot, direction) in self.controls.strike_direction.iter().enumerate() {
            out.word_lazy(
                || format!("actor[{slot}].strike.direction2b8"),
                *direction as u32,
            );
        }
        for (slot, state) in self.controls.rope.iter().enumerate() {
            for (name, word) in ["230", "234", "238", "23c", "240"]
                .into_iter()
                .zip(state.canonical_words())
            {
                out.word_lazy(|| format!("actor[{slot}].rope.{name}"), word);
            }
        }
        for (slot, state) in self.controls.mobility.iter().enumerate() {
            for (name, word) in [
                "phase",
                "before278",
                "clock180",
                "rest1d4",
                "spring1d8",
                "uses258",
            ]
            .into_iter()
            .zip(state.words())
            {
                out.word_lazy(|| format!("actor[{slot}].mobility.{name}"), word);
            }
        }
        for (slot, cells) in self.controls.animal_actor.iter().enumerate() {
            for (name, word) in [
                ("258", cells.uses_258),
                ("25c", cells.limit_25c as u32),
                ("260", cells.input_260),
                ("168", cells.selected_168),
                ("298", cells.quantity_298 as u32),
                ("29c", cells.next_29c as u32),
                ("2a4", cells.delay_2a4 as u32),
                ("2a8", cells.retained_2a8),
                ("264", cells.ordinal_264 as u32),
                ("268", cells.total_268 as u32),
            ] {
                out.word_lazy(|| format!("actor[{slot}].animal.{name}"), word);
            }
        }
        for (slot, target) in self.controls.targets.iter().enumerate() {
            out.flag_lazy(
                || format!("controls.target[{slot}].present"),
                target.is_some(),
            );
            let point = target
                .map(|v| v.point())
                .unwrap_or(w2_sim::ground_step::GroundPosition { x: 0, y: 0 });
            out.word_lazy(|| format!("controls.target[{slot}].x"), point.x as u32);
            out.word_lazy(|| format!("controls.target[{slot}].y"), point.y as u32);
        }
        let (header, indexed_digest) = match cache {
            Some(cache) => cache.inputs(self)?,
            None => (self.replay_header()?, None),
        };
        out.bytes("configuration.digest", &header.configuration);
        out.bytes("resources.digest", &header.resources);
        out.configuration(&self.configuration);
        let mut movement = vec![0; self.movement.canonical_len()];
        self.movement
            .encode_authoritative(&mut movement)
            .string_err()?;
        out.movement(&movement, &self.movement)?;
        out.mask("terrain", self.resources.terrain.mask());
        out.flag(
            "terrain.cluster.present",
            self.resources.cluster_terrain.is_some(),
        );
        if let Some(surface) = &self.resources.cluster_terrain {
            out.mask("terrain.material", surface.material.mask());
            out.wide("terrain.indexed_stride", surface.indexed_stride as u64);
            out.wide("terrain.indexed_length", surface.indexed.len() as u64);
            // Replays re-execute accepted commands rather than restoring this
            // projection. Hash every indexed pixel to keep bounded logs while
            // retaining complete colour-plane divergence detection.
            let digest = indexed_digest.unwrap_or_else(|| Sha256::digest(&surface.indexed).into());
            out.bytes("terrain.indexed.sha256", &digest);
        }
        out.word("terrain.scalar", self.resources.terrain.opaque_scalar());
        let keys = self.resources.terrain.placement_keys();
        out.word("terrain.key_count", keys.len() as u32);
        for (n, key) in keys.as_slice().iter().enumerate() {
            out.word_lazy(|| format!("terrain.key[{n}]"), *key);
        }
        let turn = &self.turn;
        out.word(
            "turn.phase",
            match turn.phase {
                TurnPhase::Selecting => 0,
                TurnPhase::Active => 1,
                TurnPhase::Retreat => 2,
                TurnPhase::Resolving => 3,
                TurnPhase::Complete => 4,
            },
        );
        out.flag("match_menu.forced_draw", self.forced_draw);
        out.flag("match_menu.pending_sudden_death", self.pending_sudden_death);
        //444270/428650 typed-word flags, one bit per original code.
        out.word("cheats.pending", u32::from(self.pending_cheats));
        out.word("cheats.shared", u32::from(self.controls.cheat_shared));
        out.flag("turn.active", turn.active.is_some());
        out.word("turn.team", u32::from(turn.active.map_or(0, |v| v.0)));
        out.word("turn.worm", u32::from(turn.active.map_or(0, |v| v.1)));
        out.word("turn.remaining", turn.turn_ms as u32);
        for team in 0..6 {
            out.word_lazy(
                || format!("team[{team}].selection_pause.a8"),
                turn.selection_pause_ms[team] as u32,
            );
            out.word_lazy(
                || format!("team[{team}].selection_pause.ac"),
                turn.selection_pause_previous_ms[team] as u32,
            );
        }
        out.word("turn.retreat", turn.retreat_ms as u32);
        out.wide("turn.revision", turn.revision);
        out.word(
            "turn.outcome",
            match turn.outcome {
                None => 0,
                Some(TurnOutcome::Draw) => 1,
                Some(TurnOutcome::Winner(team)) => u32::from(team) + 1,
            },
        );
        out.word("turn.previous_team", u32::from(turn.previous_team()));
        for (n, worm) in turn.previous_worms().into_iter().enumerate() {
            out.word_lazy(|| format!("turn.previous_worm[{n}]"), u32::from(worm));
        }
        let turn_config = turn.config();
        out.word("turn.config.seconds", u32::from(turn_config.turn_seconds));
        out.word(
            "turn.config.retreat",
            u32::from(turn_config.retreat_seconds),
        );
        out.word("turn.config.previous", u32::from(turn_config.previous_team));
        for (slot, state) in self.controls.shooting.iter().enumerate() {
            out.word_lazy(
                || format!("shooting[{slot}].phase"),
                match state.phase {
                    ShotPhase::Aiming => 0,
                    ShotPhase::Charging => 1,
                    ShotPhase::BeforeLaunch => 2,
                    ShotPhase::AfterLaunch => 3,
                    ShotPhase::Finishing => 4,
                },
            );
            for (field, value) in [
                ("aim", state.aim),
                ("charge", state.charge),
                ("remaining", state.remaining()),
            ] {
                out.word_lazy(|| format!("shooting[{slot}].{field}"), value as u32);
            }
            out.word_lazy(|| format!("shooting[{slot}].fuse"), u32::from(state.fuse));
            out.flag_lazy(|| format!("shooting[{slot}].bounce"), state.high_bounce);
            out.wide_lazy(
                || format!("shooting[{slot}].weapon"),
                self.controls.selected_weapons[slot] as u64,
            );
            out.flag_lazy(
                || format!("shooting[{slot}].selection_present"),
                self.controls.selection_present[slot],
            );
            out.word_lazy(
                || format!("shooting[{slot}].selected_stock16c"),
                self.controls.selected_quantity_16c[slot] as u32,
            );
            out.flag_lazy(
                || format!("shooting[{slot}].ammo_pending"),
                self.controls.ammo_pending[slot],
            );
        }
        for (slot, action) in self.controls.firearms.iter().enumerate() {
            let w2_sim::firearms::FirearmAction {
                phase,
                actions_used,
                shot,
                shots,
                remaining,
                repeat_remaining_ms,
            } = *action;
            let phase = match phase {
                w2_sim::firearms::FirearmPhase::Aiming => 0,
                w2_sim::firearms::FirearmPhase::Before => 1,
                w2_sim::firearms::FirearmPhase::After => 2,
                w2_sim::firearms::FirearmPhase::Finishing => 3,
                w2_sim::firearms::FirearmPhase::Retired => 4,
            };
            for (field, value) in [
                ("phase", phase),
                ("actions_used", actions_used),
                ("shot", shot),
                ("shots", shots),
                ("remaining", remaining),
                ("repeat_remaining_ms", repeat_remaining_ms),
            ] {
                out.word_lazy(|| format!("firearm[{slot}].{field}"), value as u32);
            }
            out.flag_lazy(
                || format!("firearm[{slot}].loop"),
                self.controls.firearm_loop[slot],
            );
        }
        for (slot, action) in self.controls.terrain_tools.iter().enumerate() {
            for (field, word) in [
                "phase",
                "actions_used",
                "remaining",
                "remaining_ms250",
                "torch_phase1e0",
                "torch_whole1dc",
                "torch_anchor1e4",
                "girder.present",
                "girder.variant",
                "girder.left",
                "girder.top",
                "girder.width",
                "girder.height",
            ]
            .into_iter()
            .zip(action.canonical_words())
            {
                out.word_lazy(|| format!("terrain_tool[{slot}].{field}"), word);
            }
            out.word_lazy(
                || format!("terrain_tool[{slot}].girder_variant2bc"),
                self.controls.girder_variant[slot] as u32,
            );
            for (n, word) in self.controls.tool_loop_words[slot].iter().enumerate() {
                out.word_lazy(
                    || format!("terrain_tool[{slot}].loop_parameter[{n}]"),
                    *word,
                );
            }
            out.word_lazy(
                || format!("terrain_tool[{slot}].loop_volume"),
                self.controls.tool_loop_volume[slot] as u32,
            );
        }
        for (slot, action) in self.controls.melee.iter().enumerate() {
            let w2_sim::melee::MeleeAction {
                phase,
                actions_used,
                remaining,
                kamikaze,
            } = *action;
            let w2_sim::melee::KamikazeAction { remaining_dig_ms } = kamikaze;
            let phase = match phase {
                w2_sim::melee::MeleePhase::Aiming => 0,
                w2_sim::melee::MeleePhase::Before => 1,
                w2_sim::melee::MeleePhase::Actor => 2,
                w2_sim::melee::MeleePhase::After => 3,
                w2_sim::melee::MeleePhase::Finishing => 4,
                w2_sim::melee::MeleePhase::Retired => 5,
            };
            for (field, value) in [
                ("phase", phase),
                ("actions_used", actions_used),
                ("remaining", remaining),
                ("remaining_dig_ms", remaining_dig_ms),
            ] {
                out.word_lazy(|| format!("melee[{slot}].{field}"), value as u32);
            }
        }
        for (weapon, ammo) in self.controls.ammunition.iter().enumerate() {
            for (team, value) in ammo.iter().enumerate() {
                out.word_lazy(|| format!("ammo[{weapon}][{team}]"), *value as u32);
            }
        }
        for (physical, delays) in self.controls.weapon_delays.iter().enumerate() {
            for (team, value) in delays.iter().enumerate() {
                out.word_lazy(
                    || format!("inventory.delay[{physical}][{team}]"),
                    *value as u32,
                );
            }
        }
        for (team, counter) in self.controls.inventory_team_turns.iter().enumerate() {
            out.word_lazy(|| format!("inventory.team_turns[{team}]"), *counter as u32);
        }
        for (team, worm) in self.controls.inventory_active_worms.iter().enumerate() {
            out.word_lazy(|| format!("inventory.active_worm[{team}]"), *worm);
        }
        for (team, physical) in self.controls.inventory_team_weapons.iter().enumerate() {
            out.word_lazy(|| format!("inventory.team_weapon[{team}]"), *physical);
        }
        for (team, planning) in self.controls.inventory_team_planning.iter().enumerate() {
            out.word_lazy(
                || format!("inventory.team_planning[{team}]"),
                u32::from(*planning),
            );
        }
        for (team, flag) in self.controls.homing_announced_9c.iter().enumerate() {
            out.word_lazy(|| format!("inventory.homing_announced[{team}]"), *flag);
        }
        for (team, flag) in self.controls.surrendered.iter().enumerate() {
            out.word_lazy(|| format!("inventory.surrendered[{team}]"), *flag);
        }
        for (slot, id) in self.controls.remembered_weapons.iter().enumerate() {
            out.word_lazy(
                || format!("inventory.remembered[{slot}]"),
                id.map_or(0, |id| id.raw()),
            );
        }
        for (slot, word) in self.controls.utility_accounting.iter().enumerate() {
            out.word_lazy(|| format!("inventory.accounting[{slot}]"), *word);
        }
        out.flag("context.kamikaze_started", self.kamikaze_started);
        for (index, word) in self.strike_focus.into_iter().enumerate() {
            out.word_lazy(|| format!("shared.group7_focus[{index}]"), word);
        }
        for (index, word) in self.focus_marker.into_iter().enumerate() {
            out.word_lazy(|| format!("shared.focus_marker[{index}]"), word);
        }
        let (available, available_len) = self.mine_deck.available();
        let (dealt, dealt_len) = self.mine_deck.dealt();
        out.word("mine.deck.available_len", u32::from(available_len));
        out.word("mine.deck.dealt_len", u32::from(dealt_len));
        for (n, word) in available.iter().enumerate() {
            out.word_lazy(|| format!("mine.deck.available[{n}]"), *word);
        }
        for (n, word) in dealt.iter().enumerate() {
            out.word_lazy(|| format!("mine.deck.dealt[{n}]"), *word);
        }
        for (index, word) in self.world.configuration_words().into_iter().enumerate() {
            out.word_lazy(|| format!("world.configuration[{index}]"), word);
        }
        for (index, word) in self
            .world
            .registry
            .canonical_words()
            .into_iter()
            .enumerate()
        {
            out.word_lazy(|| format!("world.registry[{index}]"), word);
        }
        out.word("registry.pending278", self.registry_activity.pending_278);
        for (group, words) in self.registry_activity.focus.iter().enumerate() {
            for (n, word) in words.iter().enumerate() {
                out.word_lazy(|| format!("registry.focus[{group}][{n}]"), *word);
            }
        }
        out.word("fire.live_flames", self.fire_state.live_flames as u32);
        out.word("fire.appearance_serial", self.fire_state.appearance_serial);
        for (index, word) in self.common_audio.canonical_words().into_iter().enumerate() {
            out.word_lazy(|| format!("common_audio.word[{index}]"), word);
        }
        out.word("fire.live_sparks", self.fire_state.live_sparks);
        for (index, word) in self.fire_state.common_sprites.canonical_words().enumerate() {
            out.word_lazy(|| format!("common_sprites.word[{index}]"), word);
        }
        out.wide("projectile_sequence", self.projectile_sequence);
        for (slot, projectile) in self.projectiles.canonical_slots() {
            out.flag_lazy(
                || format!("projectile[{slot}].present"),
                projectile.is_some(),
            );
            let Some(projectile) = projectile else {
                continue;
            };
            let body = &projectile.body;
            let super::MatchProjectile {
                body: _,
                weapon: _,
                packet,
                order,
                homing,
                constructor_pending,
                team_task_notification,
                blast_damage,
                remote,
                trail,
                dragon_ball,
                flame,
                fire_spark,
                common_debris,
                animal,
                animal_loop,
                strike_carrier,
                strike_payload,
                strike_sprite,
                mine,
                mine_word_9c,
                physical_rank,
                world,
            } = projectile;
            out.flag_lazy(
                || format!("projectile[{slot}].world.present"),
                world.is_some(),
            );
            if let Some(world) = world {
                for (index, word) in world.canonical_words().into_iter().enumerate() {
                    out.word_lazy(|| format!("projectile[{slot}].world[{index}]"), word);
                }
            }
            out.word_lazy(
                || format!("projectile[{slot}].physical_rank"),
                *physical_rank,
            );
            out.flag_lazy(
                || format!("projectile[{slot}].mine.present"),
                mine.is_some(),
            );
            out.word_lazy(
                || format!("projectile[{slot}].mine.word9c"),
                *mine_word_9c as u32,
            );
            if let Some(state) = mine {
                let w2_sim::placed_explosives::MineState {
                    profile,
                    arming_ms,
                    fuse_ms,
                    trigger_radius,
                    response_88,
                    triggered,
                    forced,
                    dud_protected,
                    dud,
                    beep_bucket,
                    water_phase,
                    water_collision_latched,
                    contact_latched,
                    removed,
                } = *state;
                out.mine_profile(&format!("projectile[{slot}].mine.profile"), profile);
                for (field, value) in [
                    ("arming_ms", arming_ms as u32),
                    ("fuse_ms", fuse_ms as u32),
                    ("radius", trigger_radius as u32),
                    ("response88", response_88),
                    ("triggered", triggered),
                    ("forced", forced),
                    ("protected", dud_protected),
                    ("dud", dud),
                    ("beep", beep_bucket as u32),
                    ("water_phase", water_phase as u32),
                    ("water_collision", water_collision_latched),
                    ("contact", contact_latched),
                    ("removed", u32::from(removed)),
                ] {
                    out.word_lazy(|| format!("projectile[{slot}].mine.{field}"), value);
                }
            }
            out.wide_lazy(|| format!("projectile[{slot}].order"), *order);
            out.flag_lazy(
                || format!("projectile[{slot}].constructor_pending"),
                *constructor_pending,
            );
            out.flag_lazy(
                || format!("projectile[{slot}].team_task_notification"),
                *team_task_notification,
            );
            out.word_lazy(
                || format!("projectile[{slot}].blast_damage"),
                *blast_damage as u32,
            );
            out.word_lazy(|| format!("projectile[{slot}].remote"), remote.word());
            out.word_lazy(
                || format!("projectile[{slot}].trail.accumulator"),
                trail.accumulator as u32,
            );
            out.word_lazy(
                || format!("projectile[{slot}].trail.motion.fraction"),
                trail.motion.fraction as u32,
            );
            out.word_lazy(
                || format!("projectile[{slot}].trail.motion.rate"),
                trail.motion.rate as u32,
            );
            for (word, value) in packet.iter().enumerate() {
                out.word_lazy(|| format!("projectile[{slot}].packet[{word}]"), *value);
            }
            out.flag_lazy(
                || format!("projectile[{slot}].homing.present"),
                homing.is_some(),
            );
            if let Some(w2_sim::homing_weapons::HomingState {
                target,
                kind,
                delay_ms,
                remaining_ms,
                initialized,
                steering_velocity,
                mode,
            }) = homing
            {
                for (field, value) in [
                    ("target_x", target.x as u32),
                    ("target_y", target.y as u32),
                    ("kind", *kind),
                    ("delay", *delay_ms as u32),
                    ("remaining", *remaining_ms as u32),
                    ("vx", steering_velocity.x as u32),
                    ("vy", steering_velocity.y as u32),
                    ("mode", *mode),
                ] {
                    out.word_lazy(|| format!("projectile[{slot}].homing.{field}"), value);
                }
                out.flag_lazy(
                    || format!("projectile[{slot}].homing.initialized"),
                    *initialized,
                );
            }
            out.wide_lazy(
                || format!("projectile[{slot}].weapon"),
                if projectile.weapon == usize::MAX {
                    u64::MAX
                } else {
                    projectile.weapon as u64
                },
            );
            out.flag_lazy(
                || format!("projectile[{slot}].strike.carrier.present"),
                strike_carrier.is_some(),
            );
            out.flag_lazy(
                || format!("projectile[{slot}].strike.payload.present"),
                *strike_payload,
            );
            out.flag_lazy(
                || format!("projectile[{slot}].strike.sprite.present"),
                strike_sprite.is_some(),
            );
            if let Some(sprite) = strike_sprite {
                for (field, word) in ["phase3b8", "rate160"]
                    .into_iter()
                    .zip(sprite.canonical_words())
                {
                    out.word_lazy(|| format!("projectile[{slot}].strike.sprite.{field}"), word);
                }
            }
            if let Some(carrier) = strike_carrier {
                for (index, word) in carrier.canonical_words().into_iter().enumerate() {
                    out.word_lazy(
                        || format!("projectile[{slot}].strike.carrier[{index}]"),
                        word,
                    );
                }
            }
            out.flag_lazy(
                || format!("projectile[{slot}].animal.present"),
                animal.is_some(),
            );
            //The descriptor primary loops (Fuse, Salvation Army, Old Woman,
            //Magic Bullet) are presentation-only handles; keep them out of the
            //canonical words so earlier logs replay unchanged.
            let canonical_loop =
                animal_loop.filter(|&cue| !matches!(cue, 0x1001d | 0x1001e | 0x10021 | 0x10022));
            out.flag_lazy(
                || format!("projectile[{slot}].animal.loop.present"),
                canonical_loop.is_some(),
            );
            out.word_lazy(
                || format!("projectile[{slot}].animal.loop.cue"),
                canonical_loop.unwrap_or(0),
            );
            if let Some(state) = animal {
                for (field, word) in state.canonical_words() {
                    out.word_lazy(|| format!("projectile[{slot}].animal.{field}"), word);
                }
            }
            out.flag_lazy(
                || format!("projectile[{slot}].dragon_ball.present"),
                dragon_ball.is_some(),
            );
            out.flag_lazy(
                || format!("projectile[{slot}].flame.present"),
                flame.is_some(),
            );
            out.flag_lazy(
                || format!("projectile[{slot}].common_debris.present"),
                common_debris.is_some(),
            );
            if let Some(debris) = common_debris {
                for (index, word) in debris.canonical_words().into_iter().enumerate() {
                    out.word_lazy(
                        || format!("projectile[{slot}].common_debris.word[{index}]"),
                        word,
                    );
                }
            }
            out.flag_lazy(
                || format!("projectile[{slot}].fire_spark.present"),
                fire_spark.is_some(),
            );
            if let Some(flame) = flame {
                for (index, word) in flame.canonical_words().into_iter().enumerate() {
                    out.word_lazy(|| format!("projectile[{slot}].flame.word[{index}]"), word);
                }
            }
            if let Some(spark) = fire_spark {
                for (index, word) in spark.canonical_words().into_iter().enumerate() {
                    out.word_lazy(
                        || format!("projectile[{slot}].fire_spark.word[{index}]"),
                        word,
                    );
                }
            }
            if let Some(w2_sim::melee::DragonBallTask {
                profile,
                packet,
                position,
                phase,
                remaining_ms,
            }) = dragon_ball
            {
                out.melee(
                    &format!("projectile[{slot}].dragon_ball.profile"),
                    w2_sim::melee::MeleeProfile::DragonBall(*profile),
                );
                for (index, word) in packet.iter().enumerate() {
                    out.word_lazy(
                        || format!("projectile[{slot}].dragon_ball.packet[{index}]"),
                        *word as u32,
                    );
                }
                out.word_lazy(
                    || format!("projectile[{slot}].dragon_ball.x"),
                    position[0] as u32,
                );
                out.word_lazy(
                    || format!("projectile[{slot}].dragon_ball.y"),
                    position[1] as u32,
                );
                out.word_lazy(
                    || format!("projectile[{slot}].dragon_ball.phase"),
                    *phase as u32,
                );
                out.word_lazy(
                    || format!("projectile[{slot}].dragon_ball.remaining_ms"),
                    *remaining_ms as u32,
                );
            } else if flame.is_none()
                && fire_spark.is_none()
                && common_debris.is_none()
                && strike_carrier.is_none()
            {
                out.body(&format!("projectile[{slot}]"), body);
            }
        }
        let super::death::DeathState {
            requested,
            animation,
            graves,
            water_bubbles,
        } = &self.deaths;
        for (slot, phase) in water_bubbles.iter().enumerate() {
            out.word_lazy(|| format!("water[{slot}].bubble_phase"), *phase);
        }
        out.flag("death.requested.present", requested.is_some());
        out.wide("death.requested.slot", requested.unwrap_or(0) as u64);
        out.flag("death.animation.present", animation.is_some());
        if let Some(super::death::DeathAnimation { slot, cues }) = animation {
            out.wide("death.animation.slot", *slot as u64);
            out.wide("death.animation.cues", *cues as u64);
        }
        for (slot, grave) in graves.iter().enumerate() {
            out.flag_lazy(|| format!("grave[{slot}].present"), grave.is_some());
            let Some(grave) = grave else { continue };
            let w2_sim::hotseat_match::Grave {
                body,
                team,
                facing,
                damage,
                wet,
                bubble_phase,
                phase,
            } = grave;
            out.body(&format!("grave[{slot}].body"), body);
            out.word_lazy(|| format!("grave[{slot}].team"), *team);
            out.word_lazy(|| format!("grave[{slot}].facing"), *facing as u32);
            out.word_lazy(|| format!("grave[{slot}].damage"), *damage as u32);
            out.flag_lazy(|| format!("grave[{slot}].wet"), *wet);
            out.word_lazy(
                || format!("grave[{slot}].bubble_phase"),
                *bubble_phase as u32,
            );
            out.word_lazy(|| format!("grave[{slot}].phase"), *phase as u32);
        }
        out.wide(
            "environment.scene_tasks.next_order",
            self.environment_scene_tasks.next_order,
        );
        for (slot, child) in self.environment_scene_tasks.slots.iter().enumerate() {
            out.flag_lazy(
                || format!("environment.scene_tasks[{slot}].present"),
                child.is_some(),
            );
            if let Some(child) = child {
                out.wide_lazy(
                    || format!("environment.scene_tasks[{slot}].order"),
                    child.order,
                );
                out.word_lazy(
                    || format!("environment.scene_tasks[{slot}].kind"),
                    match child.kind {
                        super::environment_rules::SceneTaskKind::BelowWater => 0x16,
                        super::environment_rules::SceneTaskKind::AboveWater => 0xb,
                        super::environment_rules::SceneTaskKind::MovingText { .. } => 0x18,
                    },
                );
                for (name, word) in [
                    "x",
                    "y",
                    "vx",
                    "vy",
                    "force_multiplier",
                    "phase",
                    "resource",
                ]
                .into_iter()
                .zip(child.words)
                {
                    out.word_lazy(
                        || format!("environment.scene_tasks[{slot}].{name}"),
                        word as u32,
                    );
                }
                if let super::environment_rules::SceneTaskKind::MovingText {
                    text,
                    selector,
                    rank,
                } = child.kind
                {
                    out.bytes_lazy(|| format!("environment.scene_tasks[{slot}].text"), &text);
                    out.word_lazy(
                        || format!("environment.scene_tasks[{slot}].selector"),
                        u32::from(selector),
                    );
                    out.word_lazy(|| format!("environment.scene_tasks[{slot}].rank"), rank);
                }
            }
        }
        //Append the real controller bound and425 latch; existing active4cc
        //stays in turn.retreat. Keep every prior named field/offset intact.
        out.word("turn.retreat_bound", turn.retreat_bound_ms as u32);
        out.flag(
            "turn.shooting_acknowledgement",
            turn.shooting_acknowledgement,
        );
        out.flag("turn.controls_ended", turn.controls_ended);
        out.flag("turn.controller_blocked", turn.controller_blocked);
        out.flag("turn.retirement_ready", turn.retirement_ready);
        //439c80/424 descriptor5c words: per-turn4b8 and439400-owned4fc.
        out.flag("turn.attacked", turn.attacked);
        out.flag("turn.attack_commentary", turn.attack_commentary);
        out.word("shared.active_elapsed274", self.active_elapsed_ms);
        for (slot, (started, retired)) in self
            .controls
            .inventory_started_at
            .iter()
            .zip(&self.controls.inventory_retired_at)
            .enumerate()
        {
            for (name, stamp) in [("activated160", started), ("retired164", retired)] {
                out.flag_lazy(
                    || format!("inventory.{name}[{slot}].present"),
                    stamp.is_some(),
                );
                if let Some(stamp) = stamp {
                    out.word_lazy(|| format!("inventory.{name}[{slot}].value"), *stamp);
                }
            }
        }
        if out.projection.payload.len() > w2_replay::Limits::default().snapshot_bytes {
            return Err("The match snapshot exceeds the replay limit.".to_owned());
        }
        Ok(out.projection)
    }
}
