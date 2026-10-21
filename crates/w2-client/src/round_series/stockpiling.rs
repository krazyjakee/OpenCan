//! Read-only supplies for the real retained Setup and next-round transaction.
//!
//! Shell::setup_effects remains the single merge owner. These bounded snapshots
//! describe its output and the accepted terminal input; they never debit stock,
//! choose a crate, reset delays, or replace a live inventory.

use crate::StringErr;
use crate::shell::{Shell, View};
use w2_app::{ProfileId, SessionId, TeamId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamSupplies {
    pub team: TeamId,
    pub name: String,
    pub physical_slot: usize,
    pub terminal: Option<[u8; 49]>,
    pub prepared: [u8; 49],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundSupplies {
    pub stockpiling: bool,
    pub options_source: ProfileId,
    pub weapons_source: ProfileId,
    pub terminal_session: Option<SessionId>,
    pub continuation_allowed: bool,
    pub crate_chance: u8,
    pub intelligent_crates: u8,
    pub crate_health_difference: u8,
    pub secret_weapons: bool,
    pub teams: Vec<TeamSupplies>,
}

/// Inspect the exact plan the normal factory will consume, rather than merging
/// the previous preview or reinterpreting a terminal signed stock word.
pub fn supplies(shell: &Shell) -> Result<Option<RoundSupplies>, String> {
    let Some(options) = shell.imported_options() else {
        return Ok(None);
    };
    let Some(effects) = shell.setup_effects(false)? else {
        return Ok(None);
    };
    let Some(pool) = shell.imported_teams() else {
        return Ok(None);
    };
    let selected = pool.selected(shell.team_selectors())?;
    let draft = shell.app().draft();
    if selected.len() != draft.teams.len() {
        return Err("The supply preview does not match the selected team slots.".into());
    }
    if selected.is_empty() {
        return Ok(None);
    }
    let rules = options.validated().string_err()?;
    // These are the same eligibility conditions used by Shell::setup_effects.
    // They describe its input only; the projection owns no carryover authority.
    let terminal = shell.app().round_series().and_then(|series| {
        let completed = series.rounds().last()?;
        let prior = completed.session().draft();
        (matches!(shell.view(), View::Results | View::Match)
            && shell
                .app()
                .session()
                .is_some_and(|session| session.id() == series.current_session())
            && prior.teams == draft.teams
            && prior.options == draft.options
            && prior.weapons == draft.weapons
            && prior.terrain == draft.terrain)
            .then_some(completed)
            .filter(|round| round.inventories().is_some())
    });
    let teams = draft
        .teams
        .iter()
        .zip(selected)
        .map(|(team, selected)| {
            let terminal = terminal
                .map(|round| {
                    round
                        .inventories()
                        .and_then(|rows| rows.iter().find(|row| row.team == team.team))
                        .map(|row| row.bytes)
                        .ok_or("The completed supplies are missing a selected team.")
                })
                .transpose()?;
            Ok(TeamSupplies {
                team: team.team,
                name: crate::team_library::display_narrow(
                    selected.record.team_name().string_err()?,
                ),
                physical_slot: selected.slot,
                terminal,
                prepared: effects.effects.inventories()[selected.slot],
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Some(RoundSupplies {
        stockpiling: rules.value(22).expect("checked stockpile control") != 0,
        options_source: effects.options_source,
        weapons_source: effects.weapons_source,
        terminal_session: terminal.map(|round| round.session().id()),
        continuation_allowed: shell.view() != View::Results
            || shell
                .app()
                .round_series()
                .is_some_and(|series| series.continuation_allowed().is_ok()),
        crate_chance: rules.value(23).expect("checked crate chance") as u8,
        intelligent_crates: rules.value(24).expect("checked intelligent crates") as u8,
        crate_health_difference: rules.value(25).expect("checked crate health difference") as u8,
        secret_weapons: rules.value(27).expect("checked secret weapons") != 0,
        teams,
    }))
}

/// Prepared stock uses the same signed-byte widening as the normal owner.
/// Keep the raw byte in snapshots: only presentation maps negatives to a label.
pub fn quantity_label(byte: u8) -> String {
    if (byte as i8) < 0 {
        "Unlimited".to_owned()
    } else {
        byte.to_string()
    }
}

pub(crate) fn draw_supplies(ui: &mut w2_ui::Ui, shell: &Shell) {
    let snapshot = match supplies(shell) {
        Ok(Some(snapshot)) => snapshot,
        Ok(None) => return,
        Err(error) => {
            ui.label(error);
            return;
        }
    };
    let terminal_only = shell.view() == View::Results && !snapshot.continuation_allowed;
    let title = if terminal_only {
        "Remaining round supplies"
    } else if shell.view() == View::Results {
        "Supplies for the next round"
    } else {
        "Supplies for this setup"
    };
    w2_ui::CollapsingHeader::new(title)
        .id_salt("retained-round-supplies")
        .show(ui, |ui| {
            ui.label(if snapshot.stockpiling {
                "Stockpiling: on"
            } else {
                "Stockpiling: off"
            });
            ui.label(if snapshot.stockpiling {
                "Next rounds add the weapon scheme to remaining supplies."
            } else {
                "Each new round starts with the weapon scheme."
            });
            ui.label("Crates follow the selected crate settings.");
            ui.label(format!(
                "Crate chance: {}% · Intelligent crates: {}% · Health difference: {}",
                snapshot.crate_chance,
                snapshot.intelligent_crates,
                snapshot.crate_health_difference
            ));
            ui.label(if snapshot.secret_weapons {
                "Secret weapons: on"
            } else {
                "Secret weapons: off"
            });
            for team in &snapshot.teams {
                ui.push_id(team.team.0, |ui| {
                    ui.label(&team.name);
                    for physical in 1..49 {
                        if team.prepared[physical] == 0
                            && team.terminal.is_none_or(|stock| stock[physical] == 0)
                        {
                            continue;
                        }
                        let id =
                            w2_formats::game_weapon_dispatch::GameWeaponId::new(physical as u32)
                                .expect("bounded physical inventory");
                        let label = id.metadata().long_label.unwrap_or("Weapon");
                        let prepared = quantity_label(team.prepared[physical]);
                        ui.push_id(physical, |ui| {
                            if terminal_only {
                                if let Some(terminal) = team.terminal {
                                    ui.label(format!(
                                        "{label}: {}",
                                        quantity_label(terminal[physical])
                                    ));
                                }
                            } else if let Some(terminal) = team.terminal {
                                ui.label(format!(
                                    "{label}: remaining {}; prepared {prepared}",
                                    quantity_label(terminal[physical])
                                ));
                            } else {
                                ui.label(format!("{label}: {prepared}"));
                            }
                        });
                    }
                });
            }
        });
}
