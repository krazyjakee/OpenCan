//! Typed-word cheat delivery. `444270` stores one pending flag per recognised
//! word and queues its `*** OK ***` caption; `4455b0` then sends each flag as
//! message `3f5` with its code. The core controller's `428650` case sets one
//! shared word to 1, and the derived controller's `439c80` additionally starts
//! a forced crate shower for code 2. The words are read where the original
//! reads them:
//! - `1140` (code 1): melee strength in `420580`/`421330`/`421480`.
//! - `1144` (code 3): crate priority weighting in `43bf10` and `458680`.
//! - `1148` (code 5): the walking boost in `41a850`/`41d3c0`.
//! - `114c` (code 6): backflip during a mode-75 worm in `413200`.
//! - `1150` (code 7): damage immunity in `419f60` and label lift in `41a2a0`.
//! - `1154` (code 4): `wormhit2.spr` for `wormhit1.spr` in `418f60`'s fall
//!   impact and `41a850`'s blast and contact hit particles.
//!
//! Actor-local mirrors (health context and control boost) are written once
//! here; the rest stay in [`MatchControls::cheat_shared`].
use super::root_hud::RootHud;
use super::world_objects::WorldMatchState;
use crate::StringErr;
use crate::hotseat_match::MatchControls;
use w2_sim::cheat_codes::{CHEAT_CAPTION, CHEAT_CAPTION_SELECTOR, CheatCode, CheatEffect};
use w2_sim::worm_movement::PreparedMovementSession;

/// `4455b0` sends the pending flags in this fixed order.
const SEND_ORDER: [CheatCode; 7] = [
    CheatCode::One,
    CheatCode::Four,
    CheatCode::Two,
    CheatCode::Three,
    CheatCode::Five,
    CheatCode::Six,
    CheatCode::Seven,
];

/// One bit per code, as stored in the pending and shared masks.
pub(in crate::hotseat_match) const fn bit(code: CheatCode) -> u8 {
    1 << code.raw()
}

/// `413200` sends no `406` for the team's backflip key while its current
/// worm mirrors mode `75` (the jump wind-up), unless word 6 set `114c`.
pub(in crate::hotseat_match) const fn backflip_suppressed_413200(mode: u32, shared: u8) -> bool {
    mode == 0x75 && shared & bit(CheatCode::Six) == 0
}

pub(super) fn deliver(
    pending: u8,
    movement: &mut PreparedMovementSession<48>,
    controls: &mut MatchControls,
    world: &mut WorldMatchState,
    root_hud: &mut RootHud,
) -> Result<(), String> {
    for code in SEND_ORDER {
        if pending & bit(code) == 0 {
            continue;
        }
        // 444270 queues the caption for every recognised word; a full ring
        // refuses it without affecting the flag.
        root_hud.caption_42d(CHEAT_CAPTION_SELECTOR, CHEAT_CAPTION);
        if let CheatEffect::Shared(_) = code.effect() {
            controls.cheat_shared |= bit(code);
        }
        match code {
            CheatCode::Three => world.registry.priority_1144 = true,
            // 439c80 after its base call: remaining 530 = 8, timer 52c = 0.
            CheatCode::Two => {
                world.registry.forced.remaining = 8;
                world.registry.forced.delay_ms = 0;
            }
            CheatCode::Four | CheatCode::Seven => movement
                .transact_match(|services| {
                    for slot in 0..48 {
                        let Some(actor) = services.actors()[slot].as_ref() else {
                            continue;
                        };
                        let Some(&health) = actor.health() else {
                            continue;
                        };
                        let health = if code == CheatCode::Four {
                            w2_sim::worm_movement::MovementHealth {
                                context_1154: 1,
                                ..health
                            }
                        } else {
                            w2_sim::worm_movement::MovementHealth {
                                context_1150: 1,
                                ..health
                            }
                        };
                        services.set_health(slot, health)?;
                    }
                    Ok::<_, w2_sim::worm_movement::MovementSessionError>(())
                })
                .string_err()?,
            CheatCode::Five => movement
                .transact_match(|services| {
                    for slot in 0..48 {
                        if services.actors()[slot].is_none() {
                            continue;
                        }
                        let context = services.control_context(slot)?;
                        services.set_control_context(
                            slot,
                            w2_sim::worm_movement::WormControlContext {
                                boost_1148: 1,
                                ..context
                            },
                        )?;
                    }
                    Ok::<_, w2_sim::worm_movement::MovementSessionError>(())
                })
                .string_err()?,
            CheatCode::One | CheatCode::Six => {}
        }
    }
    Ok(())
}
