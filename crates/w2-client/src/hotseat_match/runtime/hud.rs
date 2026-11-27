//! HUD observations from the authoritative runtime owner.

use super::*;

impl NormalHotseatRuntime {
    ///The current controller41e window, observed without advancing a timer,
    ///querying assets or changing the current actor or command queue.
    pub fn manual_worm_selection_available(&self) -> bool {
        !self.paused()
            && !self.computer_turn()
            && self.fault.is_none()
            && self
                .core
                .controls
                .manual_worm_candidate_from_actors(
                    &self.core.turn,
                    self.core.movement().actors(),
                    self.core.configuration.roster.counts,
                    self.core.selection_mode(),
                )
                .is_ok_and(|candidate| candidate.is_some())
    }

    ///The selected rope after its first attachment's419480 cleared168: the
    ///worm is back in65..67 and the original ignores Fire until412.
    pub fn spent_rope(&self) -> Option<w2_formats::game_weapon_dispatch::GameWeaponId> {
        if self.paused() || self.computer_turn() || self.fault.is_some() {
            return None;
        }
        if self.core.turn.phase != TurnPhase::Active
            || self.pending.iter().any(|command| {
                matches!(
                    command.action,
                    AcceptedMatchAction::Hud(HotseatAction::SelectWeapon(_))
                )
            })
        {
            return None;
        }
        let slot = physical_slot(self.core.turn.active?);
        let weapon = self
            .core
            .configuration
            .weapons
            .get(self.core.controls.selected_profile(slot)?)?;
        let mode = self.core.movement().actors()[slot]
            .as_ref()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c;
        (weapon.rope.is_some()
            && self.core.controls.animal_actor[slot].selected_168 == 0
            && matches!(mode, 0x65..=0x67))
        .then_some(weapon.id)
    }

    pub fn hud(&self) -> HotseatHud {
        let active = self.core.turn.active;
        let slot = active.map(physical_slot);
        let selected = slot.and_then(|slot| self.core.controls.selected_profile(slot));
        let shooting = slot
            .filter(|_| selected.is_some())
            .map(|slot| self.core.controls.shooting[slot]);
        let menu = slot.and_then(|slot| {
            self.core
                .controls
                .weapon_menu(&self.core.configuration, slot / 8)
                .ok()
        });
        let roster = self.core.roster();
        let text = |bytes: &[u8]| crate::team_library::display_narrow(bytes);
        let phase = self.core.turn.phase;
        let (mut notice_phase, mut notice) = match phase {
            TurnPhase::Selecting => (0, "Preparing turn".to_owned()),
            TurnPhase::Active | TurnPhase::Retreat => {
                let team = active
                    .map(|(team, _)| {
                        text(&self.core.configuration.teams[usize::from(team - 1)].name)
                    })
                    .unwrap_or_default();
                if phase == TurnPhase::Active {
                    (1, format!("{team}'s turn"))
                } else {
                    (2, format!("{team}'s retreat"))
                }
            }
            TurnPhase::Resolving => (3, "Resolving shots and deaths".to_owned()),
            TurnPhase::Complete => (4, "Match complete".to_owned()),
        };
        if self.computer_turn() {
            notice.push_str(" · Computer-controlled");
        }
        let pre_action_pause_ms = self.core.pre_action_pause_ms();
        if pre_action_pause_ms.is_some() {
            notice_phase = 5;
            notice.push_str(" · Pre-action pause");
        }
        let mut hud = HotseatHud {
            teams: self
                .core
                .configuration
                .teams
                .iter()
                .map(|team| HudTeam {
                    id: team.app_id,
                    name: text(&team.name),
                    health: roster.team_health(team.raw_team),
                })
                .collect(),
            active: active.and_then(|(team, worm)| {
                let configured = &self.core.configuration.teams[usize::from(team - 1)];
                let health = self.core.movement().actors()[physical_slot((team, worm))]?
                    .health()?
                    .current;
                Some(ActiveWorm {
                    team: configured.app_id,
                    name: text(&configured.worms[usize::from(worm - 1)]),
                    health,
                })
            }),
            weapons: menu.map_or_else(Vec::new, |menu| {
                menu.entries()
                    .map(|entry| {
                        let configured = self
                            .core
                            .configuration
                            .weapons
                            .iter()
                            .find(|weapon| weapon.id == entry.id);
                        HudWeapon {
                            id: entry.id,
                            name: entry.id.metadata().short_label.unwrap().to_owned(),
                            ammunition: Some(entry.stock),
                            available: !self.computer_turn()
                                && entry.selectable()
                                && configured.is_some_and(|configured| {
                                    configured.strike.is_none_or(|settings| {
                                        w2_sim::air_strikes::environment_allows(
                                            self.core.resources.terrain.opaque_scalar(),
                                            settings.descriptor_4c,
                                        )
                                    })
                                })
                                && self.core.turn.phase == TurnPhase::Active
                                && slot.is_some_and(|slot| {
                                    self.core.controls.firearms[slot].can_change_weapon()
                                        && self.core.controls.melee[slot].can_change_weapon()
                                        && self.core.controls.terrain_tools[slot]
                                            .can_change_weapon()
                                        && self.core.controls.mobility[slot].can_change_weapon()
                                        && self.core.movement().actors()[slot].is_some_and(
                                            |actor| {
                                                actor.words().body.contact.landing.entry.word_2a0
                                                    == 0
                                            },
                                        )
                                }),
                        }
                    })
                    .collect()
            }),
            selected_weapon: selected.map(|weapon| self.core.configuration.weapons[weapon].id),
            wind: match self.core.movement().environment().force_x {
                0 => "Calm".to_owned(),
                value if value < 0 => "Left".to_owned(),
                _ => "Right".to_owned(),
            },
            time: crate::hotseat_match::runtime::presentation::environment::status(
                &self.core,
                &match phase {
                    TurnPhase::Active => pre_action_pause_ms.map_or_else(
                        || format!("{:.1} s", f64::from(self.core.turn.turn_ms) / 1000.0),
                        |remaining| format!("Pre-action pause · {remaining} ms"),
                    ),
                    TurnPhase::Retreat => format!(
                        "Retreat · {:.1} s",
                        f64::from(self.core.turn.retreat_ms) / 1000.0
                    ),
                    _ => notice.clone(),
                },
            ),
            aim: shooting.map_or_else(
                || "—".to_owned(),
                |state| format!("{:.1}°", f64::from(state.aim) * 180.0 / 65536.0 - 90.0),
            ),
            charge: if selected.is_none() {
                "Select a weapon".to_owned()
            } else if slot.is_some_and(|slot| {
                self.core.movement().actors()[slot].is_some_and(|actor| {
                    matches!(
                        actor.words().body.contact.landing.entry.word_8c,
                        0x78..=0x7a
                    )
                })
            }) && selected.is_some_and(|index| {
                matches!(
                    self.core.configuration.weapons[index].id.value(),
                    17 | 18 | 34 | 38
                )
            }) {
                if selected
                    .is_some_and(|index| self.core.configuration.weapons[index].id.value() == 34)
                {
                    "Attached · Fire to throw".to_owned()
                } else {
                    "Attached · Fire to drop".to_owned()
                }
            } else if let Some(slot) = slot.filter(|slot| {
                self.core.movement().actors()[*slot]
                    .is_some_and(|actor| actor.words().body.contact.landing.entry.word_8c == 0x78)
            }) {
                let actor = self.core.movement().actors()[slot]
                    .as_ref()
                    .expect("checked rope owner");
                let remaining = selected
                    .and_then(|index| self.core.configuration.weapons[index].rope)
                    .and_then(|settings| {
                        self.core.controls.rope[slot]
                            .snapshot(actor)
                            .remaining_shot_text(settings.repeat_setting)
                    });
                remaining.map_or_else(
                    || "Rope attached · left/right swing · up/down reel · Jump releases".to_owned(),
                    |count| {
                        format!(
                            "Rope attached · {count} shots remaining · up/down reel · Jump releases"
                        )
                    },
                )
            } else if slot.is_some_and(|slot| {
                self.core.movement().actors()[slot]
                    .is_some_and(|actor| actor.words().body.contact.landing.entry.word_8c == 0x72)
            }) && selected
                .is_some_and(|index| self.core.configuration.weapons[index].rope.is_some())
            {
                "Rope released · Fire to re-attach".to_owned()
            } else if selected
                .is_some_and(|index| self.core.configuration.weapons[index].rope.is_some())
            {
                if slot.is_some_and(|slot| {
                    self.core.movement().actors()[slot]
                        .is_some_and(|actor| actor.words().body.contact.landing.entry.word_22c != 0)
                }) {
                    "Rope extending".to_owned()
                } else {
                    "Aim, then Fire rope".to_owned()
                }
            } else if selected
                .is_some_and(|index| self.core.configuration.weapons[index].mobility.is_some())
            {
                "Mobility tool".to_owned()
            } else if let Some((slot, tool)) = slot
                .zip(selected.and_then(|index| self.core.configuration.weapons[index].terrain_tool))
            {
                use w2_sim::terrain_tools::TerrainToolPhase;
                let action = self.core.controls.terrain_tools[slot];
                match action.phase {
                    TerrainToolPhase::Actor => format!(
                        "{} · {:.2} s · Fire to stop",
                        tool.behavior.id().label(),
                        f64::from(action.dig.remaining_ms.max(0)) / 1000.0
                    ),
                    TerrainToolPhase::Aiming => {
                        if tool.behavior.id() == w2_sim::terrain_tools::TerrainToolId::Girder {
                            "Choose size, orientation and placement".to_owned()
                        } else {
                            "Ready to dig".to_owned()
                        }
                    }
                    TerrainToolPhase::Retired => "Use complete".to_owned(),
                    _ => format!("Using {}", tool.behavior.id().label()),
                }
            } else if let Some((slot, profile)) =
                slot.zip(selected.and_then(|index| self.core.configuration.weapons[index].firearm))
            {
                let action = self.core.controls.firearms[slot];
                format!(
                    "Shot {}/{} · {} actions remaining",
                    action.shot,
                    profile.shots,
                    (profile.actions - action.actions_used).max(0)
                )
            } else if let Some((slot, weapon)) = slot
                .zip(selected.map(|index| &self.core.configuration.weapons[index]))
                .filter(|(_, weapon)| weapon.melee.is_some())
            {
                format!(
                    "{} · {} actions remaining",
                    weapon.melee.expect("checked melee selection").id().label(),
                    (weapon.melee_actions - self.core.controls.melee[slot].actions_used).max(0)
                )
            } else if selected.is_some_and(|index| {
                self.core.configuration.weapons[index]
                    .placed
                    .is_some_and(|settings| {
                        settings.family != w2_sim::placed_explosives::PlacedFamily::HolyGrenade
                    })
            }) {
                if shooting
                    .is_some_and(|state| state.phase != w2_sim::hotseat_match::ShotPhase::Aiming)
                {
                    "Placing explosive".to_owned()
                } else {
                    "Ready to place".to_owned()
                }
            } else if let Some(weapon) =
                selected.filter(|index| self.core.configuration.weapons[*index].animal.is_some())
            {
                let live: Vec<_> = self
                    .core
                    .projectiles()
                    .iter()
                    .flatten()
                    .filter(|entry| entry.weapon == weapon && entry.animal.is_some())
                    .collect();
                if live.iter().any(|entry| {
                    entry.animal.is_some_and(|state| {
                        state.phase == w2_sim::animal_weapons::AnimalPhase::Flight
                    })
                }) {
                    "Flying · left/right to steer · Fire to release".to_owned()
                } else if live.is_empty() {
                    "Ready to deploy".to_owned()
                } else {
                    format!("{} animals active", live.len())
                }
            } else if let Some((slot, strike)) =
                slot.zip(selected.and_then(|index| self.core.configuration.weapons[index].strike))
            {
                let carriers = self
                    .core
                    .projectiles()
                    .iter()
                    .flatten()
                    .filter(|entry| entry.strike_carrier.is_some())
                    .count();
                let payloads = self
                    .core
                    .projectiles()
                    .iter()
                    .flatten()
                    .filter(|entry| entry.strike_payload)
                    .count();
                if strike.carrier.horizontal_percent != 0 {
                    let direction = match self.core.controls.strike_direction[slot] {
                        -1 => "from right",
                        _ => "from left",
                    };
                    format!("Strike {direction} · {carriers} carriers · {payloads} payloads")
                } else {
                    format!("Strike · {carriers} carriers · {payloads} payloads")
                }
            } else {
                shooting.map_or_else(
                    || "—".to_owned(),
                    |state| format!("{}%", state.charge * 100 / 65536),
                )
            },
            fuse: if selected
                .is_some_and(|weapon| self.core.configuration.weapons[weapon].mobility.is_some())
            {
                "Not applicable".to_owned()
            } else if selected
                .is_some_and(|weapon| self.core.configuration.weapons[weapon].strike.is_some())
            {
                self.core
                    .projectiles()
                    .iter()
                    .flatten()
                    .filter(|entry| entry.strike_payload && Some(entry.weapon) == selected)
                    .map(|entry| entry.body.primary_fuse_ms.max(0))
                    .min()
                    .map_or_else(
                        || "No live payload fuse".to_owned(),
                        |remaining| {
                            format!("Payload · {:.2} s remaining", f64::from(remaining) / 1000.0)
                        },
                    )
            } else {
                self.core
                    .projectiles()
                    .iter()
                    .flatten()
                    .find(|projectile| Some(projectile.weapon) == selected)
                    .map_or_else(
                        || {
                            selected.zip(shooting).map_or_else(
                                || "—".to_owned(),
                                |(weapon, state)| {
                                    fuse_before_launch(&self.core.configuration, weapon, state.fuse)
                                },
                            )
                        },
                        |projectile| {
                            if let Some(mine) = projectile.mine {
                                if mine.dud != 0 {
                                    "Dud mine".to_owned()
                                } else if mine.arming_ms != 0 {
                                    format!(
                                        "Arming · {:.2} s",
                                        f64::from(mine.arming_ms.max(0)) / 1000.0
                                    )
                                } else if mine.triggered != 0 {
                                    format!(
                                        "Triggered · {:.2} s",
                                        f64::from(mine.fuse_ms.max(0)) / 1000.0
                                    )
                                } else {
                                    "Armed mine".to_owned()
                                }
                            } else {
                                let remaining = projectile
                                    .body
                                    .primary_fuse_ms
                                    .max(0)
                                    .wrapping_add(projectile.body.secondary_fuse_ms.max(0));
                                format!("{:.2} s remaining", f64::from(remaining) / 1000.0)
                            }
                        },
                    )
            },
            paused: self.paused(),
            turn_notice: Some(TurnNotice {
                // A presentation revision distinguishes phase transitions
                // without altering the authoritative turn revision or clocks.
                revision: self
                    .core
                    .turn
                    .revision
                    .wrapping_mul(6)
                    .wrapping_add(notice_phase),
                text: notice,
            }),
        };
        if let Some(state) = shooting.filter(|_| {
            selected.is_some_and(|index| {
                super::super::controls::bounce::selectable(&self.core.configuration, index)
            })
        }) {
            hud.fuse.push_str(" · ");
            hud.fuse
                .push_str(super::super::controls::bounce::label(state.high_bounce));
        }
        hud
    }
}

/// The fuse a throw would really take: a scheme's fixed fuse beats the
/// number-key choice, and a weapon with neither has no fuse to show.
fn fuse_before_launch(
    configuration: &crate::hotseat_match::CheckedHotseatSetup,
    weapon: usize,
    chosen: u8,
) -> String {
    let fixed_ms = configuration.weapons[weapon].ballistic.primary_fuse_ms;
    if fixed_ms != 0 {
        format!("{} s", f64::from(fixed_ms) / 1000.0)
    } else if super::super::controls::fuse::selectable(configuration, weapon) {
        format!("{} s", chosen + 1)
    } else {
        "Not applicable".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::fuse_before_launch;

    /// #99: a scheme's Override fuse locks the number keys, so the HUD must
    /// not keep showing the retained choice while a 20 s fuse burns.
    #[test]
    fn the_hud_shows_the_fuse_a_throw_will_really_take() {
        let mut configuration = crate::hotseat_match::tests::start().configuration;
        let grenade = configuration
            .weapons
            .iter()
            .position(|weapon| weapon.id.value() == 5)
            .expect("the fixture arms the Grenade");
        assert_eq!(fuse_before_launch(&configuration, grenade, 2), "3 s");
        assert_eq!(fuse_before_launch(&configuration, grenade, 4), "5 s");

        configuration.weapons[grenade].ballistic.primary_fuse_ms = 20_000;
        assert_eq!(fuse_before_launch(&configuration, grenade, 2), "20 s");
        configuration.weapons[grenade].ballistic.primary_fuse_ms = 2_500;
        assert_eq!(fuse_before_launch(&configuration, grenade, 2), "2.5 s");
    }

    #[test]
    fn a_weapon_without_a_fuse_does_not_show_the_retained_choice() {
        let mut configuration = crate::hotseat_match::tests::start().configuration;
        let weapon = configuration
            .weapons
            .iter()
            .position(|weapon| weapon.id.value() == 5)
            .expect("the fixture arms the Grenade");
        let id = configuration.weapons[weapon].id.index();
        configuration.weapon_discriminators[id] = [4, 0, 0];
        assert_eq!(
            fuse_before_launch(&configuration, weapon, 2),
            "Not applicable"
        );
    }
}
