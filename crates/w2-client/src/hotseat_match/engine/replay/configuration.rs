//! Stable configuration and resource identity encoding.

use super::*;

impl Builder {
    pub(super) fn seed_provenance(&mut self, provenance: w2_app::SeedProvenance) {
        self.word(
            "seed.provenance",
            match provenance {
                w2_app::SeedProvenance::ExplicitRequest => 1,
                w2_app::SeedProvenance::ImportedRecord => 2,
                w2_app::SeedProvenance::CallerResolved => 3,
            },
        );
    }

    pub(super) fn ballistic(&mut self, name: &str, profile: &BallisticProfile) {
        // Exhaustive destructuring makes new modeled profile fields an explicit
        // schema review, rather than silently excluding them from replays.
        let BallisticProfile {
            force_velocity_percent,
            force_wind_percent,
            force_random_percent,
            force_gravity_percent,
            bounce_percent,
            friction_percent,
            collision_mask,
            impact_detonation_mask,
            primary_fuse_ms,
            secondary_fuse_ms,
            late_fuse_notice,
        } = *profile;
        for (field, value) in [
            ("velocity", force_velocity_percent),
            ("wind", force_wind_percent),
            ("random", force_random_percent),
            ("gravity", force_gravity_percent),
            ("bounce", bounce_percent),
            ("friction", friction_percent),
            ("primary_fuse", primary_fuse_ms),
            ("secondary_fuse", secondary_fuse_ms),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), value as u32);
        }
        self.word_lazy(|| format!("{name}.collision_mask"), collision_mask);
        self.word_lazy(|| format!("{name}.impact_mask"), impact_detonation_mask);
        self.flag_lazy(|| format!("{name}.late_notice"), late_fuse_notice);
    }
    pub(super) fn firearm(&mut self, name: &str, profile: w2_sim::firearms::FirearmProfile) {
        let w2_sim::firearms::FirearmProfile {
            id,
            actions,
            retreat_ms,
            shots,
            repeat_delay_ms,
            trigger_spread_degrees,
            rays,
            ray_spread_degrees,
            collision_mask,
            impulse_percent,
            damage,
            damage_variation_percent,
            effect_word,
            range_pixels,
        } = profile;
        for (field, value) in [
            ("id", id.raw()),
            ("actions", actions as u32),
            ("retreat_ms", retreat_ms as u32),
            ("shots", shots as u32),
            ("repeat_delay", repeat_delay_ms as u32),
            ("trigger_spread", trigger_spread_degrees as u32),
            ("rays", rays as u32),
            ("ray_spread", ray_spread_degrees as u32),
            ("collision_mask", collision_mask),
            ("impulse", impulse_percent as u32),
            ("damage", damage as u32),
            ("damage_variation", damage_variation_percent as u32),
            ("effect", effect_word),
            ("range", range_pixels as u32),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), value);
        }
    }
    pub(super) fn melee(&mut self, name: &str, profile: w2_sim::melee::MeleeProfile) {
        use w2_sim::melee::*;
        self.word_lazy(|| format!("{name}.id"), profile.id().raw());
        let fields: Vec<(&str, i32)> = match profile {
            MeleeProfile::FirePunch(FirePunchProfile {
                damage,
                angle_degrees,
                strength,
                jump_percent,
            }) => vec![
                ("damage", damage),
                ("angle", angle_degrees),
                ("strength", strength),
                ("jump_percent", jump_percent),
            ],
            MeleeProfile::DragonBall(DragonBallProfile {
                initial_sound,
                contact_sound,
                resource,
                damage,
                strength,
                angle_degrees,
                active_ms,
            }) => vec![
                ("initial_sound", initial_sound as i32),
                ("contact_sound", contact_sound as i32),
                ("resource", resource as i32),
                ("damage", damage),
                ("strength", strength),
                ("angle", angle_degrees),
                ("active_ms", active_ms),
            ],
            MeleeProfile::Kamikaze(KamikazeProfile {
                dig_ms,
                blast_power,
                initial_sound,
                damage,
                strength,
                angle_degrees,
            }) => vec![
                ("dig_ms", dig_ms),
                ("blast_power", blast_power),
                ("initial_sound", initial_sound as i32),
                ("damage", damage),
                ("strength", strength),
                ("angle", angle_degrees),
            ],
            MeleeProfile::Prod(ProdProfile {
                damage,
                strength,
                angle_degrees,
            }) => vec![
                ("damage", damage),
                ("strength", strength),
                ("angle", angle_degrees),
            ],
            MeleeProfile::BaseballBat(BatProfile { damage, strength }) => {
                vec![("damage", damage), ("strength", strength)]
            }
        };
        for (field, value) in fields {
            self.word_lazy(|| format!("{name}.{field}"), value as u32);
        }
    }
    pub(super) fn strike_payload(
        &mut self,
        name: &str,
        payload: super::super::air_strikes::StrikePayload,
    ) {
        let p = payload.projectile();
        self.ballistic(&format!("{name}.ballistic"), &p.ballistic);
        for (field, word) in [
            ("body_mode", p.body_mode),
            ("blast_power", p.blast_power as u32),
            ("blast_variation", p.blast_variation_percent as u32),
            ("impulse", p.impulse_percent as u32),
            ("blast_y_offset", p.blast_y_offset_percent as u32),
            ("remote", p.remote.word()),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), word);
        }
        self.flag_lazy(|| format!("{name}.homing.present"), p.homing.is_some());
        if let Some(homing) = p.homing {
            for (field, word) in [
                ("kind", homing.kind),
                ("delay", homing.delay_ms as u32),
                ("duration", homing.duration_ms as u32),
            ] {
                self.word_lazy(|| format!("{name}.homing.{field}"), word);
            }
        }
        let v = payload.visual();
        for (field, word) in [
            ("footprint", v.footprint_selector),
            ("sprite", v.sprite),
            ("sprite_kind", v.sprite_kind),
            ("extra_sprite", v.extra_sprite),
            ("trail_lifetime", v.trail_lifetime_percent as u32),
            ("dry_trail", v.trail.dry_rate as u32),
            ("wet_trail", v.trail.wet_rate as u32),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), word);
        }
        let contact = payload.contact_state();
        self.flag_lazy(|| format!("{name}.contact.present"), contact.is_some());
        if let Some(contact) = contact {
            for (field, word) in [
                ("edge_mask", contact.edge_mask),
                ("reverse", contact.reverse_percent as u32),
                ("remaining", contact.remaining as u32),
            ] {
                self.word_lazy(|| format!("{name}.contact.{field}"), word);
            }
        }
        if let super::super::air_strikes::StrikePayload::Special(p) = payload {
            self.flag_lazy(
                || format!("{name}.contact_blast.present"),
                p.contact_blast.is_some(),
            );
            if let Some(blast) = p.contact_blast {
                self.word_lazy(
                    || format!("{name}.contact_blast.edge_mask"),
                    blast.edge_mask,
                );
            }
        }
        let (kind, cue, power, variation, impulse) = match payload {
            super::super::air_strikes::StrikePayload::Ordinary(p) => (
                0,
                p.contact_cue,
                p.contact_power,
                p.contact_variation,
                p.contact_impulse,
            ),
            super::super::air_strikes::StrikePayload::Sheep(p) => (
                1,
                0,
                p.contact_blast_power,
                p.contact_blast_variation_percent,
                p.contact_blast_impulse_percent,
            ),
            super::super::air_strikes::StrikePayload::Special(p) => {
                let blast = p.contact_blast;
                (
                    2,
                    p.contact_cue,
                    blast.map_or(0, |p| p.power),
                    blast.map_or(0, |p| p.variation_percent),
                    blast.map_or(0, |p| p.impulse_percent),
                )
            }
        };
        for (field, word) in [
            ("family", kind),
            ("contact_cue", cue),
            ("contact_power", power as u32),
            ("contact_variation", variation as u32),
            ("contact_impulse", impulse as u32),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), word);
        }
        let fire = payload.fire();
        self.flag_lazy(|| format!("{name}.fire.present"), fire.is_some());
        if let Some(fire) = fire {
            for (field, word) in [
                ("generation", u32::from(fire.generation_setting)),
                ("decay", fire.decay_span as u32),
                ("child_delay", fire.child_delay_ms as u32),
            ] {
                self.word_lazy(|| format!("{name}.fire.{field}"), word);
            }
        }
    }

    pub(super) fn mine_profile(
        &mut self,
        name: &str,
        profile: w2_sim::placed_explosives::MineProfile,
    ) {
        let w2_sim::placed_explosives::MineProfile {
            trigger_radius,
            arming_ms,
            proximity_mask,
            fuse_ms,
            retained_y_bias,
            retained_impulse,
            blast_power,
            retained_variation,
        } = profile;
        for (field, value) in [
            ("radius", trigger_radius as u32),
            ("arming_ms", arming_ms as u32),
            ("proximity_mask", proximity_mask),
            ("fuse_ms", fuse_ms as u32),
            ("y_bias", retained_y_bias as u32),
            ("impulse", retained_impulse as u32),
            ("power", blast_power as u32),
            ("variation", retained_variation as u32),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), value);
        }
    }
    pub(super) fn configuration(&mut self, setup: &CheckedHotseatSetup) {
        let CheckedHotseatSetup {
            cpu,
            teams,
            roster,
            start_order,
            turn,
            weapons,
            weapon_discriminators,
            weapon_selection_words,
            weapon_action_limits,
            initial_weapon_delays,
            initial_inventories,
            gravity,
            wind_percent,
            friction_byte,
            fall_damage_percent,
            round_seconds,
            water_rise_pixels,
            reduce_energy,
            turn_off_user_select,
            hide_time,
            worm_selection_mode,
            pre_action_pause_seconds,
            initial_retreat_seconds,
            scene_detail,
            nuclear,
            match_menu_scope,
            force_borders,
            dud_mines,
            girder_restrict_word,
            initial_fuse_seconds,
            secret_weapons,
        } = setup;
        self.flag("config.cpu.present", cpu.is_some());
        if let Some(cpu) = cpu {
            for (index, word) in cpu.search_policy().identity_words().into_iter().enumerate() {
                self.word_lazy(|| format!("config.cpu.policy[{index}]"), word);
            }
            for (team, &byte) in cpu.team_bytes.iter().enumerate() {
                self.word_lazy(|| format!("config.cpu.team[{team}]"), byte as u32);
            }
            self.word("config.cpu.descriptor_count", cpu.descriptors.len() as u32);
            for (index, &(physical, descriptor)) in cpu.descriptors.iter().enumerate() {
                self.word_lazy(
                    || format!("config.cpu.descriptor[{index}].physical"),
                    u32::from(physical),
                );
                for (cell, word) in descriptor.cells.into_iter().enumerate() {
                    self.word_lazy(
                        || format!("config.cpu.descriptor[{index}].cell[{cell}]"),
                        word as u32,
                    );
                }
            }
        }
        self.word("config.team_count", teams.len() as u32);
        self.word(
            "config.start_order.explicit_first_team",
            u32::from(start_order.explicit_first_team),
        );
        self.word(
            "config.start_order.starting_index",
            u32::from(start_order.starting_index),
        );
        self.flag(
            "config.start_order.frontend_seed.present",
            start_order.frontend_seed.is_some(),
        );
        self.word(
            "config.start_order.frontend_seed",
            start_order.frontend_seed.unwrap_or(0),
        );
        self.flag(
            "config.start_order.frontend_state.present",
            start_order.frontend_state.is_some(),
        );
        self.word(
            "config.start_order.frontend_state",
            start_order.frontend_state.unwrap_or(0),
        );
        for (runtime, constructor) in start_order.constructor_ordinals.iter().enumerate() {
            self.word_lazy(
                || format!("config.start_order.constructor[{runtime}]"),
                u32::from(*constructor),
            );
        }
        for (n, team) in teams.iter().enumerate() {
            self.wide_lazy(
                || format!("config.teams[{n}].name_length"),
                team.name.len() as u64,
            );
            self.bytes_lazy(|| format!("config.teams[{n}].name"), &team.name);
            for (worm, name) in team.worms.iter().enumerate() {
                self.wide_lazy(
                    || format!("config.teams[{n}].worm[{worm}].name_length"),
                    name.len() as u64,
                );
                self.bytes_lazy(|| format!("config.teams[{n}].worm[{worm}].name"), name);
            }
            self.wide_lazy(|| format!("config.teams[{n}].app_id"), team.app_id.0);
            self.word_lazy(
                || format!("config.teams[{n}].raw_team"),
                u32::from(team.raw_team),
            );
            self.wide_lazy(
                || format!("config.teams[{n}].selected_slot"),
                team.selected_slot as u64,
            );
            self.word_lazy(
                || format!("config.roster[{n}].count"),
                u32::from(roster.counts[n]),
            );
            for (worm, health) in roster.health[n].iter().enumerate() {
                self.word_lazy(
                    || format!("config.roster[{n}].health[{worm}]"),
                    *health as u32,
                );
            }
        }
        self.word("config.turn_seconds", u32::from(turn.turn_seconds));
        self.word("config.retreat_seconds", u32::from(turn.retreat_seconds));
        self.word(
            "config.initial_retreat_seconds",
            u32::from(*initial_retreat_seconds),
        );
        self.word("config.previous_team", u32::from(turn.previous_team));
        self.word("config.gravity", *gravity as u32);
        self.word("config.wind_percent", u32::from(*wind_percent));
        self.word("config.friction", u32::from(*friction_byte));
        self.word("config.fall_damage", u32::from(*fall_damage_percent));
        self.word("config.round_seconds", u32::from(*round_seconds));
        self.word("config.water_rise_pixels", u32::from(*water_rise_pixels));
        self.flag("config.reduce_energy", *reduce_energy);
        self.flag("config.turn_off_user_select", *turn_off_user_select);
        self.flag("config.hide_time", *hide_time);
        self.word(
            "config.pre_action_pause_seconds",
            u32::from(*pre_action_pause_seconds),
        );
        self.word(
            "config.worm_selection_mode",
            u32::from(*worm_selection_mode),
        );
        let super::super::special_weapons::NuclearSettings {
            mode,
            actions,
            retirement_ms,
        } = nuclear;
        self.word("config.nuclear.mode", *mode);
        self.word("config.nuclear.actions", *actions as u32);
        self.word("config.nuclear.retirement_ms", *retirement_ms as u32);
        self.word("config.match_menu_scope", *match_menu_scope as u32);
        self.flag("config.force_borders", *force_borders);
        self.flag("config.dud_mines", *dud_mines);
        self.word(
            "config.girder_restrict_word",
            u32::from(*girder_restrict_word),
        );
        self.word("config.initial_fuse", u32::from(*initial_fuse_seconds));
        self.flag("config.secret_weapons", *secret_weapons);
        self.wide("config.weapon_count", weapons.len() as u64);
        for (physical, words) in weapon_discriminators.iter().enumerate() {
            for (offset, word) in [0x64, 0x68, 0x6c].into_iter().zip(words) {
                self.word_lazy(
                    || format!("config.descriptor[{physical}].word_{offset:x}"),
                    *word,
                );
            }
        }
        for (physical, word) in weapon_selection_words.iter().enumerate() {
            self.word_lazy(|| format!("config.descriptor[{physical}].word_48"), *word);
        }
        for (physical, word) in weapon_action_limits.iter().enumerate() {
            self.word_lazy(
                || format!("config.descriptor[{physical}].word_50"),
                *word as u32,
            );
        }
        for (physical, word) in initial_weapon_delays.iter().enumerate() {
            self.word_lazy(|| format!("config.initial_delay[{physical}]"), *word);
        }
        for (team, inventory) in initial_inventories.iter().enumerate() {
            self.bytes_lazy(|| format!("config.initial_inventory[{team}]"), inventory);
        }
        for (n, weapon) in weapons.iter().enumerate() {
            let MatchWeapon {
                id,
                ballistic,
                blast_power,
                blast_variation_percent,
                impulse_percent,
                blast_y_offset_percent,
                fixed_power_percent,
                ammo,
                body_mode,
                homing,
                children,
                remote,
                firearm,
                melee,
                melee_actions,
                melee_retreat_ms,
                fire,
                fire_retreat_ms,
                fire_selection_word,
                animal,
                strike,
                mobility,
                rope,
                placed,
                terrain_tool,
            } = *weapon;
            self.flag_lazy(
                || format!("config.weapon[{n}].terrain_tool.present"),
                terrain_tool.is_some(),
            );
            if let Some(tool) = terrain_tool {
                self.word_lazy(
                    || format!("config.weapon[{n}].terrain_tool.id"),
                    tool.behavior.id().raw(),
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].terrain_tool.actions"),
                    tool.actions as u32,
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].terrain_tool.retreat"),
                    tool.retreat_ms as u32,
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].terrain_tool.fallback_selection_word"),
                    u32::from(tool.fallback_selection_word),
                );
                if let w2_sim::terrain_tools::TerrainToolProfile::BlowTorch(dig)
                | w2_sim::terrain_tools::TerrainToolProfile::PneumaticDrill(dig) = tool.behavior
                {
                    for (field, value) in [
                        ("damage", dig.damage),
                        ("strength", dig.strength),
                        ("angle", dig.angle_degrees),
                        ("duration_ms", dig.duration_ms),
                    ] {
                        self.word_lazy(
                            || format!("config.weapon[{n}].terrain_tool.{field}"),
                            value as u32,
                        );
                    }
                }
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].placed.present"),
                placed.is_some(),
            );
            if let Some(settings) = placed {
                self.word_lazy(
                    || format!("config.weapon[{n}].placed.id"),
                    settings.family.physical_id(),
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].placed.actions"),
                    settings.manual_actions as u32,
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].placed.retirement"),
                    settings.retire_ms as u32,
                );
                self.flag_lazy(
                    || format!("config.weapon[{n}].placed.fixed.present"),
                    settings.shared_fixed_power_percent.is_some(),
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].placed.fixed"),
                    settings.shared_fixed_power_percent.unwrap_or(0) as u32,
                );
                match settings.body {
                    super::super::placed_explosives::PlacedBodyProfile::Mine(profile) => {
                        self.word_lazy(|| format!("config.weapon[{n}].placed.body_kind"), 1);
                        self.mine_profile(&format!("config.weapon[{n}].placed.mine"), profile);
                    }
                    super::super::placed_explosives::PlacedBodyProfile::Shared(profile) => {
                        self.word_lazy(|| format!("config.weapon[{n}].placed.body_kind"), 2);
                        self.word_lazy(
                            || format!("config.weapon[{n}].placed.secondary_stop"),
                            profile.fuse_policy.secondary_requires_stop,
                        );
                    }
                }
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].rope.present"),
                rope.is_some(),
            );
            if let Some(profile) = rope {
                self.word_lazy(
                    || format!("config.weapon[{n}].rope.retirement"),
                    profile.retirement_ms as u32,
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].rope.repeat"),
                    profile.repeat_setting as i32 as u32,
                );
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].mobility.present"),
                mobility.is_some(),
            );
            if let Some(profile) = mobility {
                for (field, word) in [
                    ("id", profile.id.raw()),
                    ("selection", profile.selection_word),
                    ("retirement", profile.retreat_ms as u32),
                    ("delay", profile.initial_delay),
                    ("parameter6c", profile.parameter_6c),
                ] {
                    self.word_lazy(|| format!("config.weapon[{n}].mobility.{field}"), word);
                }
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].strike.present"),
                strike.is_some(),
            );
            if let Some(strike) = strike {
                self.strike_payload(
                    &format!("config.weapon[{n}].strike.payload"),
                    strike.payload,
                );
                for (field, value) in [
                    ("physical", strike.id.physical()),
                    ("descriptor4c", strike.descriptor_4c),
                    ("selection", u32::from(strike.selection_word)),
                    ("retreat", strike.retreat_ms as u32),
                    ("carrier.sprite", strike.carrier.sprite),
                    ("carrier.count", strike.carrier.count as u32),
                    ("carrier.spacing", strike.carrier.spacing as u32),
                    (
                        "carrier.horizontal",
                        strike.carrier.horizontal_percent as u32,
                    ),
                    ("carrier.cue", strike.carrier.constructor_cue),
                    (
                        "carrier.fixed_radius",
                        u32::from(strike.carrier.fixed_radius),
                    ),
                ] {
                    self.word_lazy(|| format!("config.weapon[{n}].strike.{field}"), value);
                }
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].animal.present"),
                animal.is_some(),
            );
            if let Some(profile) = animal {
                for (field, value) in [
                    ("id", profile.id.physical_id()),
                    (
                        "secondary_requires_rest",
                        u32::from(profile.secondary_requires_rest),
                    ),
                    ("secondary_cue", profile.secondary_fuse_cue),
                    ("control_bc", profile.control_word_bc as u32),
                    ("launch_power", profile.launch_power_percent as u32),
                    ("footprint", profile.footprint_selector),
                    ("sprite", profile.sprite),
                    ("sprite_kind", profile.sprite_kind),
                    ("extra_sprite", profile.extra_sprite),
                    ("dry_trail", profile.trail.dry_rate as u32),
                    ("wet_trail", profile.trail.wet_rate as u32),
                ] {
                    self.word_lazy(|| format!("config.weapon[{n}].animal.{field}"), value);
                }
                for (index, word) in profile.mode4_words.into_iter().enumerate() {
                    self.word_lazy(
                        || format!("config.weapon[{n}].animal.mode4[{index}]"),
                        word as u32,
                    );
                }
                for (index, word) in profile.flight_words.into_iter().enumerate() {
                    self.word_lazy(
                        || format!("config.weapon[{n}].animal.flight[{index}]"),
                        word,
                    );
                }
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].fire.present"),
                fire.is_some(),
            );
            self.word_lazy(
                || format!("config.weapon[{n}].fire.retreat_ms"),
                fire_retreat_ms as u32,
            );
            self.word_lazy(
                || format!("config.weapon[{n}].fire.selection_word"),
                u32::from(fire_selection_word),
            );
            if let Some(w2_sim::fire_hazards::PetrolFire {
                generation_setting,
                decay_span,
                child_delay_ms,
            }) = fire
            {
                self.word_lazy(
                    || format!("config.weapon[{n}].fire.generation"),
                    u32::from(generation_setting),
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].fire.decay_span"),
                    decay_span as u32,
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].fire.child_delay_ms"),
                    child_delay_ms as u32,
                );
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].melee.present"),
                melee.is_some(),
            );
            self.word_lazy(
                || format!("config.weapon[{n}].melee_actions"),
                melee_actions as u32,
            );
            self.word_lazy(
                || format!("config.weapon[{n}].melee_retreat_ms"),
                melee_retreat_ms as u32,
            );
            if let Some(profile) = melee {
                self.melee(&format!("config.weapon[{n}].melee"), profile);
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].firearm.present"),
                firearm.is_some(),
            );
            if let Some(profile) = firearm {
                self.firearm(&format!("config.weapon[{n}].firearm"), profile);
            }
            self.word_lazy(|| format!("config.weapon[{n}].id"), id.index() as u32);
            self.word_lazy(|| format!("config.weapon[{n}].body_mode"), body_mode);
            self.word_lazy(|| format!("config.weapon[{n}].remote"), remote.word());
            self.flag_lazy(
                || format!("config.weapon[{n}].homing.present"),
                homing.is_some(),
            );
            if let Some(w2_sim::homing_weapons::HomingProfile {
                kind,
                delay_ms,
                duration_ms,
            }) = homing
            {
                for (field, value) in [
                    ("kind", kind),
                    ("delay", delay_ms as u32),
                    ("duration", duration_ms as u32),
                ] {
                    self.word_lazy(|| format!("config.weapon[{n}].homing.{field}"), value);
                }
            }
            self.flag_lazy(
                || format!("config.weapon[{n}].children.present"),
                children.is_some(),
            );
            if let Some(super::super::super::configuration::SecondaryWeapon {
                launch,
                ballistic,
                body_mode,
                blast_power,
                blast_variation_percent,
                impulse_percent,
                blast_y_offset_percent,
                homing,
                remote,
            }) = children
            {
                let w2_sim::homing_weapons::MortarChildren {
                    count,
                    power_percent,
                    power_variation_percent,
                    angle_degrees,
                    spread_degrees,
                } = launch;
                self.ballistic(
                    &format!("config.weapon[{n}].children.ballistic"),
                    &ballistic,
                );
                self.word_lazy(
                    || format!("config.weapon[{n}].children.remote"),
                    remote.word(),
                );
                self.flag_lazy(
                    || format!("config.weapon[{n}].children.homing.present"),
                    homing.is_some(),
                );
                if let Some(w2_sim::homing_weapons::HomingProfile {
                    kind,
                    delay_ms,
                    duration_ms,
                }) = homing
                {
                    for (field, value) in [
                        ("kind", kind),
                        ("delay", delay_ms as u32),
                        ("duration", duration_ms as u32),
                    ] {
                        self.word_lazy(
                            || format!("config.weapon[{n}].children.homing.{field}"),
                            value,
                        );
                    }
                }
                for (field, value) in [
                    ("count", i32::from(count)),
                    ("power", power_percent),
                    ("power_variation", power_variation_percent),
                    ("angle", angle_degrees),
                    ("spread", spread_degrees),
                    ("body_mode", body_mode as i32),
                    ("blast", blast_power),
                    ("blast_variation", blast_variation_percent),
                    ("impulse", impulse_percent),
                    ("y_offset", blast_y_offset_percent),
                ] {
                    self.word_lazy(
                        || format!("config.weapon[{n}].children.{field}"),
                        value as u32,
                    );
                }
            }
            self.ballistic(&format!("config.weapon[{n}].ballistic"), &ballistic);
            for (field, value) in [
                ("blast", blast_power),
                ("variation", blast_variation_percent),
                ("impulse", impulse_percent),
                ("y_offset", blast_y_offset_percent),
                ("fixed_power", fixed_power_percent),
            ] {
                self.word_lazy(|| format!("config.weapon[{n}].{field}"), value as u32);
            }
            for (team, value) in ammo.into_iter().enumerate() {
                self.word_lazy(
                    || format!("config.weapon[{n}].ammo[{team}]"),
                    u32::from(value),
                );
            }
        }
        //Presence preserves unavailable provenance independently of all256
        //supplied byte values; action wire identities remain unchanged.
        self.flag("config.scene_detail.present", scene_detail.is_some());
        self.word(
            "config.scene_detail.value",
            scene_detail.map_or(0, u32::from),
        );
    }
}

impl MatchCore {
    pub fn replay_header(&self) -> Result<w2_replay::Header, String> {
        let mut config = Builder::new();
        config.configuration(&self.configuration);
        config.seed_provenance(self.acceptance.seed.provenance);
        for (index, word) in self.world.configuration_words().into_iter().enumerate() {
            config.word_lazy(|| format!("world.configuration[{index}]"), word);
        }
        let mut resources = Builder::new();
        resources.bytes(
            "landscape.source",
            self.resources.identity.landscape_digest(),
        );
        resources.bytes(
            "sprites.source",
            self.resources.identity.sprite_archive_digest(),
        );
        resources.word("decoder", self.resources.identity.decoder_revision());
        resources.flag(
            "cluster_terrain.present",
            self.resources.cluster_terrain.is_some(),
        );
        if let Some(surface) = &self.resources.cluster_terrain {
            resources.bytes("cluster_terrain.theme", &surface.theme_digest);
            resources.bytes("cluster_terrain.soil", surface.soil.as_ref());
            resources.word("cluster_terrain.grass", u32::from(surface.grass));
            for (index, rgb) in surface.colors.iter().enumerate() {
                resources.bytes_lazy(|| format!("cluster_terrain.colors[{index}]"), rgb);
            }
        }
        resources.flag("melee_masks.present", self.resources.melee_masks.is_some());
        if let Some(masks) = &self.resources.melee_masks {
            for (index, mask) in masks.iter().enumerate() {
                resources.mask(&format!("melee_mask[{index}]"), mask.mask());
                resources.word_lazy(
                    || format!("melee_mask[{index}].offset_x"),
                    mask.offset.0 as u32,
                );
                resources.word_lazy(
                    || format!("melee_mask[{index}].offset_y"),
                    mask.offset.1 as u32,
                );
            }
        }
        resources.flag("fire_masks.present", self.resources.fire_masks.is_some());
        if let Some(masks) = &self.resources.fire_masks {
            for (index, mask) in masks.iter().enumerate() {
                resources.mask(&format!("fire_mask[{index}]"), mask.mask());
                resources.word_lazy(
                    || format!("fire_mask[{index}].offset_x"),
                    mask.offset.0 as u32,
                );
                resources.word_lazy(
                    || format!("fire_mask[{index}].offset_y"),
                    mask.offset.1 as u32,
                );
            }
        }
        resources.flag("tool_masks.present", self.resources.tool_masks.is_some());
        if self.resources.tool_masks.is_some() {
            for (index, kind) in w2_sim::terrain_tools::DigMask::ALL.into_iter().enumerate() {
                for (name, mask) in [
                    ("tool_mask", self.resources.tool_mask(kind)?),
                    ("tool_ring", self.resources.tool_ring(kind)?),
                ] {
                    resources.mask(&format!("{name}[{index}]"), mask.mask());
                    resources
                        .word_lazy(|| format!("{name}[{index}].offset_x"), mask.offset.0 as u32);
                    resources
                        .word_lazy(|| format!("{name}[{index}].offset_y"), mask.offset.1 as u32);
                }
            }
        }
        resources.flag("girder_bank.present", self.resources.girder_bank.is_some());
        if let Some(bank) = &self.resources.girder_bank {
            for index in 0..bank.len() {
                let variant =
                    w2_sim::terrain_tools::GirderVariant::checked(index as i32, bank.len())
                        .expect("checked Girder resource table index");
                let image = bank.image(variant)?;
                resources.bytes_lazy(|| format!("girder_bank[{index}].source"), image.bytes());
            }
        }
        for (name, rings) in [
            (
                "melee_ring",
                self.resources
                    .melee_rings
                    .as_ref()
                    .map(|rings| rings.as_slice()),
            ),
            (
                "fire_ring",
                self.resources
                    .fire_rings
                    .as_ref()
                    .map(|rings| rings.as_slice()),
            ),
        ] {
            resources.flag_lazy(|| format!("{name}.present"), rings.is_some());
            if let Some(rings) = rings {
                for (index, ring) in rings.iter().enumerate() {
                    resources.mask(&format!("{name}[{index}]"), ring.mask());
                    resources
                        .word_lazy(|| format!("{name}[{index}].offset_x"), ring.offset.0 as u32);
                    resources
                        .word_lazy(|| format!("{name}[{index}].offset_y"), ring.offset.1 as u32);
                }
            }
        }
        resources.flag(
            "world_holders.present",
            self.resources.world_footprints.is_some(),
        );
        if let Some(holders) = &self.resources.world_footprints {
            for kind in [
                super::super::world_objects::WorldFootprint::Crate,
                super::super::world_objects::WorldFootprint::OilDrum,
            ] {
                let holder = holders.get(kind);
                let name = format!("world_holder[{}]", kind.selector());
                resources.mask(&name, holder.mask());
                resources.word_lazy(|| format!("{name}.offset_x"), holder.offset.0 as u32);
                resources.word_lazy(|| format!("{name}.offset_y"), holder.offset.1 as u32);
            }
        }
        resources.mask("worm", self.resources.worm.mask());
        resources.mask("projectile", self.resources.projectile.mask());
        for (name, footprint) in [
            ("worm", &self.resources.worm),
            ("projectile", &self.resources.projectile),
        ] {
            resources.word_lazy(|| format!("{name}.offset_x"), footprint.offset.0 as u32);
            resources.word_lazy(|| format!("{name}.offset_y"), footprint.offset.1 as u32);
        }
        for sprite in &self.resources.sprites {
            let entry = self.resources.pose(sprite.resource, 0)?;
            resources.word("sprite.resource", sprite.resource);
            //Selected Water.dir sprites are independent from Gfx.dir. Bind
            //every actual prepared record so a changed water asset cannot
            //silently replay under the same source identity.
            resources.bytes("sprite.bytes", &Sha256::digest(&sprite.bytes));
            resources.word("sprite.rate", entry.rate_10 as u32);
            resources.word("sprite.loop", entry.loop_14);
            resources.word("sprite.divisor", entry.divisor_18 as u32);
        }
        Ok(w2_replay::Header {
            profile: self.acceptance.profile.0,
            seed: self.acceptance.seed.value,
            configuration: Sha256::digest(&config.projection.payload).into(),
            resources: Sha256::digest(&resources.projection.payload).into(),
            snapshot_version: SNAPSHOT_VERSION,
        })
    }
}
