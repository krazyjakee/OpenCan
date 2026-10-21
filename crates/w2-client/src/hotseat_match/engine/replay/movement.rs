//! Body encoding and named ranges in the prepared movement owner schema.

use super::*;

impl Builder {
    pub(super) fn body(&mut self, name: &str, body: &w2_sim::hotseat_match::BallisticBody) {
        self.ballistic(&format!("{name}.profile"), &body.profile);
        self.flag_lazy(|| format!("{name}.contact.present"), body.contact.is_some());
        if let Some(w2_sim::hotseat_match::ProjectileContactState {
            edge_mask,
            reverse_percent,
            remaining,
        }) = body.contact
        {
            self.word_lazy(|| format!("{name}.contact.edge_mask"), edge_mask);
            self.word_lazy(
                || format!("{name}.contact.reverse_percent"),
                reverse_percent as u32,
            );
            self.word_lazy(|| format!("{name}.contact.remaining"), remaining as u32);
        }
        for (field, value) in [
            ("x", body.position.x),
            ("y", body.position.y),
            ("vx", body.velocity.x),
            ("vy", body.velocity.y),
            ("impact_vx", body.impact_velocity.x),
            ("impact_vy", body.impact_velocity.y),
            ("fuse1", body.primary_fuse_ms),
            ("fuse2", body.secondary_fuse_ms),
            ("angular_velocity", body.angular_velocity),
            ("angular_phase", body.angular_phase),
            ("motion.vx", body.motion.velocity.x),
            ("motion.vy", body.motion.velocity.y),
            ("motion.a0", body.motion.force_a0),
            ("motion.a4", body.motion.force_a4),
            ("motion.a8", body.motion.force_a8),
            ("motion.b4", body.motion.contact_b4),
            ("motion.b8", body.motion.contact_b8),
            ("motion.bc", body.motion.contact_bc),
            ("motion.direction", body.motion.direction_word),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), value as u32);
        }
        for (field, value) in [
            ("mask", body.collision_mask),
            ("force", body.active_force),
            ("sleeping", body.sleeping),
            ("held90", body.held_word),
            ("guard_ec", body.guard_ec),
            ("impulse94", body.impulse_scale as u32),
            ("wet", body.wet_word),
        ] {
            self.word_lazy(|| format!("{name}.{field}"), value);
        }
        for (field, value) in [
            ("enabled", body.enabled),
            ("detonating", body.detonation_requested),
            ("removed", body.removed),
            ("notice", body.notice_pending()),
        ] {
            self.flag_lazy(|| format!("{name}.{field}"), value);
        }
    }

    /// Label the existing explicit LE prepared-owner schema. Bytes continue to
    /// come from its sole encoder; this only describes that encoder's ranges.
    /// A schema/size change fails here until this version's map is reviewed.
    pub(super) fn movement(
        &mut self,
        bytes: &[u8],
        owner: &w2_sim::worm_movement::PreparedMovementSession<48>,
    ) -> Result<(), String> {
        let mut cursor = 0usize;
        // Traverse and validate every versioned range even without labels.
        // Formatting the diagnostic names is needed only by public projections.
        macro_rules! part {
            ($out:expr, $name:expr, $length:expr $(, $expected:expr)? $(,)?) => {{
                let length = $length;
                let end = cursor.checked_add(length).ok_or("Prepared projection field range overflow.")?;
                let value = bytes.get(cursor..end).ok_or("Prepared projection field map is truncated.")?;
                $(if value != $expected {
                    return Err("Prepared projection schema requires a replay field-map review.".to_owned());
                })?
                $out.bytes_lazy(|| $name, value);
                cursor = end;
            }};
        }
        part!(self, "movement.schema".to_owned(), 8, b"W2MS\x02\0\0\0");
        part!(self, "movement.next_tick".to_owned(), 8);
        for name in [
            "accepted_counter",
            "registry_counter",
            "rng.state_1138",
            "rng.state_113c",
            "rng.state_30c8",
            "terrain.category",
            "terrain.class",
            "terrain.vx",
            "terrain.vy",
            "environment.waterline",
            "environment.force_x",
            "environment.force_y",
            "environment.context",
            "slot_count",
        ] {
            part!(self, format!("movement.{name}"), 4);
        }
        for (slot, actor) in owner.actors().iter().enumerate() {
            let prefix = if self.track_fields {
                format!("actor[{slot}]")
            } else {
                String::new()
            };
            part!(self, format!("{prefix}.present"), 4);
            let Some(actor) = actor else { continue };
            part!(
                self,
                format!("{prefix}.control_schema"),
                8,
                b"W2PC\x05\0\0\0"
            );
            part!(
                self,
                format!("{prefix}.movement_schema"),
                8,
                b"W2PM\x03\0\0\0"
            );
            for name in [
                "entry.word_78",
                "entry.mode",
                "entry.word_a0",
                "entry.word_104",
                "entry.word_130",
                "entry.word_134",
                "entry.word_138",
                "entry.word_154",
                "entry.word_18c",
                "entry.word_210",
                "entry.word_22c",
                "entry.word_2a0",
                "vy",
                "x",
                "y",
                "vx",
                "angle",
                "angular_velocity",
                "wake",
                "landing.word_224",
                "landing.word_228",
                "horizontal_scale",
                "vertical_scale",
                "tangent_scale",
                "response",
                "contact.vx",
                "contact.vy",
                "contact.word_19c",
                "facing",
                "body.word_84",
                "body.word_90",
                "body.word_98",
                "body.word_a4",
                "body.word_a8",
                "body.word_7c",
                "body.word_128",
                "body.word_f8",
                "body.word_fc",
                "body.word_100",
                "control.word_94",
                "control.word_13c",
                "control.word_144",
                "control.word_14c",
                "control.word_1cc",
                "control.word_1dc",
                "control.word_1e0",
                "control.word_1e4",
                "control.word_214",
                "control.word_218",
                "control.word_270",
                "control.word_274",
            ] {
                part!(self, format!("{prefix}.{name}"), 4);
            }
            for row in 0..17 {
                let row_name = if !self.track_fields {
                    String::new()
                } else if row == 0 {
                    "current".to_owned()
                } else {
                    format!("queue[{}]", row - 1)
                };
                for name in ["phase", "resource", "rate", "loop", "divisor"] {
                    part!(self, format!("{prefix}.provider.{row_name}.{name}"), 4);
                }
            }
            for name in [
                "provider.tail",
                "provider.cursor",
                "context.input_gate",
                "context.boost",
                "context.secondary",
                "state_flag_return",
                "idle_team_gate",
                "resources.count",
            ] {
                part!(self, format!("{prefix}.{name}"), 4);
            }
            for row in 0..w2_sim::worm_movement::MAX_MOVEMENT_RESOURCES {
                for name in ["present", "resource", "rate", "loop", "divisor"] {
                    part!(self, format!("{prefix}.resources[{row}].{name}"), 4);
                }
            }
            // These sanitized request rows are explicit zeros in the versioned
            // underlying owner schema; they are not retained presentation data.
            part!(self, format!("{prefix}.sanitized_requests.count"), 4);
            part!(
                self,
                format!("{prefix}.sanitized_requests.rows"),
                w2_sim::worm_movement::MAX_MOVEMENT_REQUESTS * 20,
            );
            for name in [
                "common.word_1a8",
                "common.word_1ac",
                "common.word_1c4",
                "common.word_1c8",
                "common.word_1d0",
                "reconcile.word_188",
                "reconcile.word_1a4",
            ] {
                part!(self, format!("{prefix}.{name}"), 4);
            }
            const COMBAT_FIELDS: [&str; w2_sim::worm_movement::MatchCombatState::WORDS] = [
                "word_ec",
                "hit_latch_158",
                "damage_1ec",
                "word_204",
                "word_208",
                "last_voice_280",
                "repeated_hits_284",
            ];
            for name in COMBAT_FIELDS {
                part!(self, format!("{prefix}.combat.{name}"), 4);
            }
            for name in ["anchor108.x", "anchor108.y", "length110", "count114"] {
                part!(self, format!("{prefix}.constraint.{name}"), 4);
            }
            for segment in 0..w2_sim::mobility_tools::constraint::CONSTRAINT_SEGMENTS {
                for field in ["word0", "angle4"] {
                    part!(
                        self,
                        format!("{prefix}.constraint.segment130[{segment}].{field}"),
                        4,
                    );
                }
            }
            const TOOL_FIELDS: [&str; w2_sim::worm_movement::MatchToolWords::WORDS] = [
                "word140",
                "word2ac",
                "coefficient_c0.present",
                "coefficient_c0.value",
                "coefficient_c8.present",
                "coefficient_c8.value",
                "clearance198.present",
                "clearance198.value",
                "roster_f00",
                "roster_f80",
                "roster_60c0",
            ];
            for name in TOOL_FIELDS {
                part!(self, format!("{prefix}.tools.{name}"), 4);
            }
            part!(self, format!("{prefix}.health.present"), 4);
            if actor.health().is_some() {
                for name in [
                    "current",
                    "pending",
                    "word_178",
                    "word_17c",
                    "word_190",
                    "word_1fc",
                    "word_200",
                    "context_1150",
                    "context_1154",
                ] {
                    part!(self, format!("{prefix}.health.{name}"), 4);
                }
                part!(self, format!("{prefix}.health.sanitized_notifications"), 48);
            }
        }
        if cursor != bytes.len() {
            return Err(
                "Prepared projection field map has incompatible trailing fields.".to_owned(),
            );
        }
        Ok(())
    }
}
