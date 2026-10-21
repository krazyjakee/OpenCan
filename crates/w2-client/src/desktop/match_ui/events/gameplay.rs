//! Text fallback for actual committed state transitions, independent of sound
//! selection or playback. These descriptions do not claim original commentary.
use crate::hotseat_match::MatchTickReceipt;
use std::collections::VecDeque;
use w2_app::SessionId;
use w2_sim::hotseat_match::{TurnEffect, TurnOutcome};
use w2_sim::world_objects::CratePickupNotice;
use w2_ui as ui;

const MAX_NOTICES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GameplayNotice {
    HealthRemoved {
        team: u32,
        worm: u32,
        amount: i32,
        remaining: i32,
    },
    WormRemoved {
        team: u32,
        worm: u32,
    },
    TurnStarted {
        team: u8,
        worm: u8,
    },
    ControlsEnded {
        team: u8,
    },
    AttackLaunched,
    ActorStatus {
        team: u32,
        physical: u32,
        stock: Option<i32>,
        fuse_seconds: Option<i32>,
        high_bounce: Option<bool>,
        quantity: Option<i32>,
    },
    Explosion {
        x: i32,
        y: i32,
    },
    TerrainChanged,
    ObjectWaterEffect,
    WeaponCrateDropped {
        team: u32,
    },
    CrateCollected {
        team: u32,
        worm: u32,
        contents: CratePickupNotice,
    },
    SuddenDeath,
    WeaponDelaysEnded {
        team: u8,
        physical_mask: u64,
    },
    Completed(TurnOutcome),
}

impl GameplayNotice {
    fn text(self) -> String {
        match self {
            Self::HealthRemoved {
                team,
                worm,
                amount,
                remaining,
            } => format!(
                "Team {team} worm {worm} · Health removed: {amount} · Remaining health: {remaining}"
            ),
            Self::WormRemoved { team, worm } => {
                format!("Team {team} worm {worm} · Removed from the match")
            }
            Self::TurnStarted { team, worm } => format!("Team {team} worm {worm} · Turn started"),
            Self::ControlsEnded { team } => format!("Team {team} · Controls ended"),
            Self::AttackLaunched => "Attack launched".to_owned(),
            Self::ActorStatus {
                team,
                physical,
                stock,
                fuse_seconds,
                high_bounce,
                quantity,
            } => {
                //Explicit client fallback, not a reconstruction of the external
                //41a540 format/name strings. Public suffixes are independent;
                //45bd70 stock privacy must not discard the rest of this notice.
                let mut text = format!("Team {team} · Weapon selector {physical}");
                if let Some(stock) = stock.filter(|stock| *stock > 0) {
                    text.push_str(&format!(" · Stock: {stock}"));
                }
                if let Some(seconds) = fuse_seconds {
                    text.push_str(&format!(" · Fuse: {seconds} seconds"));
                }
                if let Some(high) = high_bounce {
                    text.push_str(if high {
                        " · Bounce: high"
                    } else {
                        " · Bounce: low"
                    });
                }
                if let Some(quantity) = quantity {
                    text.push_str(&format!(" · Quantity: {quantity}"));
                }
                text
            }
            Self::Explosion { x, y } => {
                format!("Explosion at landscape position {}, {}", x >> 16, y >> 16)
            }
            Self::TerrainChanged => "Landscape changed".to_owned(),
            Self::ObjectWaterEffect => "An object splashed into water".to_owned(),
            Self::WeaponCrateDropped { team } => {
                format!("Weapon crate dropped · Team context {team}")
            }
            Self::CrateCollected {
                team,
                worm,
                contents,
            } => {
                let contents =
                    match contents {
                        CratePickupNotice::Health(amount) => {
                            format!("health crate; configured amount {amount}")
                        }
                        CratePickupNotice::Weapon { physical, quantity } => {
                            let name = w2_formats::game_weapon_dispatch::GameWeaponId::new(
                                physical as u32,
                            )
                            .ok()
                            .and_then(|id| id.metadata().long_label)
                            .map_or_else(|| format!("weapon selector {physical}"), str::to_owned);
                            format!("weapon crate; {name}; quantity {quantity}")
                        }
                        CratePickupNotice::Sentinel => {
                            "special crate; original announcement is unavailable".to_owned()
                        }
                    };
                format!("Team {team} worm {worm} collected {contents}")
            }
            Self::SuddenDeath => "Sudden death".to_owned(),
            Self::WeaponDelaysEnded {
                team,
                physical_mask,
            } => {
                let names = (1..=48)
                    .filter(|raw| physical_mask & (1u64 << *raw) != 0)
                    .map(|raw| {
                        w2_formats::game_weapon_dispatch::GameWeaponId::new(raw)
                            .ok()
                            .and_then(|id| id.metadata().short_label)
                            .map_or_else(|| format!("weapon {raw}"), str::to_owned)
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Team {team} · Weapon delays ended: {names}")
            }
            Self::Completed(TurnOutcome::Winner(team)) => {
                format!("Round complete · Team {team} wins")
            }
            Self::Completed(TurnOutcome::Draw) => "Round complete · Draw".to_owned(),
        }
    }
}

/// Borrow only the successful receipt, never the later mutable roster. Health
/// notices retain their own order; the reported terminal turn is last. Relative
/// sound/event interleaving is not inferred from separate receipt categories.
pub(crate) fn project_gameplay_notices(
    receipt: &MatchTickReceipt,
    removed_actors: &[[u32; 2]],
) -> Vec<GameplayNotice> {
    let mut notices = VecDeque::with_capacity(MAX_NOTICES);
    let mut push = |notice| {
        if notices.len() == MAX_NOTICES {
            notices.pop_front();
        }
        notices.push_back(notice);
    };
    for (_, request) in &receipt.health_requests {
        let words = request.notification.payload_words();
        if words[2] != 0 {
            push(GameplayNotice::HealthRemoved {
                team: words[0],
                worm: words[1],
                amount: words[2] as i32,
                remaining: request.notification.health_after(),
            });
        }
    }
    //These are explicit typed receipt categories, not a reconstruction of a
    //cross-category event timeline or original speech/commentary ordering.
    //Each row comes from successful committed work; painting emits nothing.
    for _ in &receipt.launches {
        push(GameplayNotice::AttackLaunched);
    }
    for blast in &receipt.blasts {
        push(GameplayNotice::Explosion {
            x: blast.position.x,
            y: blast.position.y,
        });
    }
    if receipt.terrain_changed {
        push(GameplayNotice::TerrainChanged);
    }
    for _ in &receipt.world_water_effects {
        push(GameplayNotice::ObjectWaterEffect);
    }
    for notice in &receipt.world_drops {
        push(GameplayNotice::WeaponCrateDropped { team: notice.team });
    }
    for notice in &receipt.world_pickups {
        push(GameplayNotice::CrateCollected {
            team: notice.collector[0],
            worm: notice.collector[1],
            contents: notice.contents,
        });
    }
    for (team, notice) in &receipt.inventory_unlocks {
        if notice.physical_mask & ((1_u64 << 49) - 2) != 0 {
            push(GameplayNotice::WeaponDelaysEnded {
                team: *team,
                physical_mask: notice.physical_mask,
            });
        }
    }
    //Each snapshot was captured at its successful producing actor visit.
    //Keep multiple changes in receipt order, rather than querying later stock
    //or treating fuse/bounce/quantity classification as a priority chain.
    for (team, status) in &receipt.actor_statuses {
        push(GameplayNotice::ActorStatus {
            team: *team as u32 + 1,
            physical: status.physical,
            stock: (status.selected_stock > 0).then_some(status.selected_stock),
            fuse_seconds: status.fuse_seconds,
            high_bounce: status.high_bounce,
            quantity: status.quantity,
        });
    }
    for notice in &receipt.environment_notices {
        match notice {
            crate::hotseat_match::EnvironmentNotice::SuddenDeath => {
                push(GameplayNotice::SuddenDeath)
            }
        }
    }
    //This category comes from an ephemeral before/after observation of the
    //same successful normal transaction. It names removal, never its cause.
    for &[team, worm] in removed_actors {
        push(GameplayNotice::WormRemoved { team, worm });
    }
    match receipt.turn {
        TurnEffect::None => {}
        TurnEffect::Started { team, worm } => push(GameplayNotice::TurnStarted { team, worm }),
        TurnEffect::ControlsEnded { team } => push(GameplayNotice::ControlsEnded { team }),
        TurnEffect::Completed(outcome) => push(GameplayNotice::Completed(outcome)),
    }
    notices.into_iter().collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GameplayLog {
    lines: VecDeque<(u64, GameplayNotice)>,
}

impl GameplayLog {
    pub(super) fn observe(&mut self, serial: u64, notices: &[GameplayNotice]) {
        for &notice in notices {
            if self.lines.len() == MAX_NOTICES {
                self.lines.pop_front();
            }
            self.lines.push_back((serial, notice));
        }
    }

    /// The latest committed match event, for the caption overlay.
    pub(super) fn latest(&self) -> Option<String> {
        self.lines.back().map(|(_, notice)| notice.text())
    }

    pub(super) fn draw(&self, ui: &mut ui::Ui, session: SessionId) {
        let Some((_, latest)) = self.lines.back() else {
            return;
        };
        ui.push_id(("committed-match-descriptions", session), |ui| {
            let text = latest.text();
            let response = ui.label(&text);
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_label("Latest match event");
                node.set_value(text);
                node.set_description("A text fallback from committed match state; it does not select speech or advance gameplay.");
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
            });
            ui.collapsing("Recent match events", |ui| {
                for (index, (serial, notice)) in self.lines.iter().enumerate() {
                    ui.push_id((serial, index), |ui| { ui.label(notice.text()); });
                }
            });
        });
    }
}
