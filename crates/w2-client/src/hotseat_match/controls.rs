//! Logical controls consumed inside the existing accepted movement transaction.

pub(super) mod actor_draw;
pub(super) mod bounce;
pub(super) mod fuse;
pub(super) mod inventory;
mod poses;

use poses::{aim_pose, aim_resources, phase_mode, prefire_pose, selected_aim};

/// The aim `weapon` can actually hold nearest `aim`: its own positions
/// (Kamikaze's eighth turns, the Blow Torch's three) and limits (Bat, Mortar).
pub(in crate::hotseat_match) fn reachable_aim(weapon: MatchWeapon, aim: i32) -> i32 {
    selected_aim(weapon, aim.clamp(0, 0x10000))
}

use super::{CheckedHotseatSetup, MatchWeapon, PreparedMatchResources};
use w2_sim::hotseat_match::{ShootingState, ShotEffect, ShotPhase, TurnPhase, TurnState};
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::{
    MovementMatchServices, MovementSessionError, MovementTerrain, PreparedControl,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchAction {
    Movement(u32),
    SelectWeapon(usize),
    SetTarget(w2_sim::homing_weapons::WorldTarget),
    ///Internal original CPU411 packet. Public human commands keep their own
    ///checked target/strike-direction admission and cannot forge CPU origin.
    CpuTarget([u32; 5]),
    SetStrikeDirection(i32),
    SetGirderVariant(i32),
    CycleWeapon,
    CycleWorm,
    Aim {
        up: bool,
        down: bool,
    },
    ///Modern pointer aim: the same Aim, except it sends no422, so the
    ///manual next-worm window stays open. Only the human runtime emits it.
    PointerAim {
        up: bool,
        down: bool,
    },
    CycleFuse,
    SetFuse(u8),
    SetQuantity(u8),
    SetBounce(bool),
    BeginCharge,
    ReleaseFire,
    Cancel,
    Skip,
    Surrender,
}

impl MatchAction {
    ///Pointer aim's aiming is exactly the aim keys'; only its422 differs.
    pub(in crate::hotseat_match) const fn pointer_as_aim(self) -> Self {
        match self {
            Self::PointerAim { up, down } => Self::Aim { up, down },
            action => action,
        }
    }
}

/// Host context captured when a human chooses a world point. Original target
/// words are not trusted as an implicit actor/tick/turn owner capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchTargetRequest {
    pub tick: w2_sim::TickIndex,
    pub epoch: u64,
    pub owner: [u32; 2],
    pub position: w2_sim::ground_step::GroundPosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchCommand {
    pub actor_slot: usize,
    pub action: MatchAction,
}

type ControlVisit = (bool, Option<(usize, [u32; 11])>, bool);

///Additional real class2 actor cells not already in ShootingState/entry2a0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AnimalActorCells {
    pub selected_168: u32,
    pub quantity_298: i32,
    pub next_29c: i32,
    pub uses_258: u32,
    pub limit_25c: i32,
    pub input_260: u32,
    pub delay_2a4: i32,
    pub retained_2a8: u32,
    pub ordinal_264: i32,
    pub total_268: i32,
}
impl AnimalActorCells {
    //4182a0/query266 explicitly initializes298=3. Other cells are zeroed.
    pub const fn new() -> Self {
        Self {
            selected_168: 0,
            quantity_298: 3,
            next_29c: 0,
            uses_258: 0,
            limit_25c: 1,
            input_260: 1,
            delay_2a4: 0,
            retained_2a8: 0,
            ordinal_264: 0,
            total_268: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchControls {
    pub shooting: [ShootingState; 48],
    pub firearms: [w2_sim::firearms::FirearmAction; 48],
    pub firearm_loop: [bool; 48],
    pub melee: [w2_sim::melee::MeleeAction; 48],
    pub(super) terrain_tools: [w2_sim::terrain_tools::TerrainToolAction; 48],
    pub(super) girder_variant: [i32; 48],
    ///Parameters/volume of the same actor314 loop. Presence remains the
    ///existing firearm_loop authority, shared by the original68..71 prefix.
    pub(super) tool_loop_words: [[u32; 4]; 48],
    pub(super) tool_loop_volume: [i32; 48],
    pub selected_weapons: [usize; 48],
    ///False is original physical0/no selection. The dormant index is storage,
    ///never permission to treat prepared vector0 as the selected weapon.
    pub selection_present: [bool; 48],
    ///415e10/415e40 per-worm PHYSICAL memory. A48-zero live selection does
    ///not overwrite it; None is the original physical0 remembered selector.
    pub remembered_weapons: [Option<w2_formats::game_weapon_dispatch::GameWeaponId>; 48],
    ///415540/415cf0 parallel table uses PHYSICAL IDs, unlike ammunition's
    ///prepared profile indices. No stock is copied into this delay table.
    pub weapon_delays: inventory::delays::Delays,
    ///The same team94 signed activation counters used by413/407d30.
    pub inventory_team_turns: [i32; 6],
    ///415ad0 retains each team's actual413 worm; actor416 supplies zero.
    pub inventory_active_worms: [u32; 6],
    ///TEAM409520 word4 is the last admitted TEAM412 physical selector.
    ///It can change before a later actor422ae0 principal refuses selection.
    pub inventory_team_weapons: [u32; 6],
    ///Immutable checked physical-to-prepared profile lookup for TEAM98 stock
    ///operations. This is configuration metadata, not a second stock table.
    pub(super) inventory_physical_profiles: [Option<usize>; 49],
    ///TEAM409520 word3 (b0): TEAM413/420 sets, TEAM421 clears.
    ///Actor-only manual413 resets actor260 without changing this team latch.
    pub inventory_team_planning: [bool; 6],
    pub(in crate::hotseat_match) actor_draw: [actor_draw::ActorDrawState; 48],
    ///Actual controller4b4:422 locks manual selection until the next438fd0.
    pub manual_selection_locked: bool,
    ///415df0 full team flags;4159d0 queries eligibility, never worm damage.
    pub surrendered: [u32; 6],
    ///Team object9c: set when409210 queues WeaponHoming3b for that team's
    ///homing delay expiry (message428); cleared by its412 activation (408349).
    pub homing_announced_9c: [u32; 6],
    ///Actual416080 per-team/per-worm accounting DWORDs. The shared451950
    ///allocation explicitly clears their covered range before415520/415540.
    ///These are neither stock nor health/score and have no independent clock.
    pub(super) utility_accounting: [u32; 48],
    ///Actual413/416 stamps from shared274; None means no proved actor event,
    ///not a guessed constructor timestamp. Retired actors retain their stamp.
    pub(super) inventory_started_at: [Option<u32>; 48],
    pub(super) inventory_retired_at: [Option<u32>; 48],
    ///422ae0 snapshot16c, separate from the live shared ammunition table.
    pub selected_quantity_16c: [i32; 48],
    pub(super) animal_actor: [AnimalActorCells; 48],
    pub(super) rope: [super::engine::ninja_rope::RopeState; 48],
    pub(super) mobility: [super::engine::mobility_tools::MobilityAction; 48],
    /// Original415540 sign-extends the GAME inventory byte. Every negative
    /// value denotes inexhaustible ammunition, not just byte255.
    pub ammunition: [[i32; 6]; w2_formats::game_weapon_dispatch::GAME_WEAPON_SLOTS],
    /// Original weapon consumer424 arms a debit;425 consumes it once when
    /// the completed shooting sequence leaves its action modes.
    pub ammo_pending: [bool; 48],
    pub targets: [Option<w2_sim::homing_weapons::WorldTarget>; 48],
    pub(super) strike_direction: [i32; 48],
    ///Shared1140..1154 typed-word words set by428650's3f5 case, one bit per
    ///code (`engine::cheats`). 4403e0 clears all six at match start.
    pub(in crate::hotseat_match) cheat_shared: u8,
}

impl MatchControls {
    pub fn new(configuration: &CheckedHotseatSetup) -> Self {
        let ammunition = inventory::initialize(&configuration.weapons);
        let initial = core::array::from_fn::<_, 6, _>(|team| {
            inventory::first_profile(
                &ammunition,
                &configuration.weapons,
                &configuration.weapon_selection_words,
                team,
            )
        });
        let selection_present = core::array::from_fn(|slot| {
            slot % 8 < usize::from(configuration.roster.counts[slot / 8])
                && initial[slot / 8].is_some()
        });
        Self {
            shooting: [ShootingState::new(configuration.initial_fuse_seconds - 1, false)
                .expect("checked match fuse"); 48],
            selected_weapons: core::array::from_fn(|slot| initial[slot / 8].unwrap_or(0)),
            selection_present,
            remembered_weapons: core::array::from_fn(|slot| {
                initial[slot / 8]
                    .filter(|_| selection_present[slot])
                    .map(|index| configuration.weapons[index].id)
            }),
            weapon_delays: inventory::delays::initialize(
                &configuration.weapons,
                &ammunition,
                &configuration.initial_weapon_delays,
            ),
            inventory_team_turns: [0; 6],
            inventory_active_worms: [0; 6],
            inventory_team_weapons: [0; 6],
            inventory_physical_profiles: core::array::from_fn(|physical| {
                configuration
                    .weapons
                    .iter()
                    .position(|weapon| weapon.id.index() == physical)
            }),
            inventory_team_planning: [false; 6],
            actor_draw: [actor_draw::ActorDrawState::new(); 48],
            manual_selection_locked: false,
            surrendered: [0; 6],
            homing_announced_9c: [0; 6],
            utility_accounting: [0; 48],
            inventory_started_at: [None; 48],
            inventory_retired_at: [None; 48],
            selected_quantity_16c: [0; 48],
            animal_actor: core::array::from_fn(|slot| {
                let mut cells = AnimalActorCells::new();
                if let Some(tool) = initial[slot / 8]
                    .filter(|_| selection_present[slot])
                    .and_then(|index| configuration.weapons[index].terrain_tool)
                {
                    cells.selected_168 = tool.behavior.id().raw();
                }
                cells
            }),
            rope: [super::engine::ninja_rope::RopeState::default(); 48],
            mobility: [super::engine::mobility_tools::MobilityAction::default(); 48],
            firearms: [w2_sim::firearms::FirearmAction::default(); 48],
            firearm_loop: [false; 48],
            melee: [w2_sim::melee::MeleeAction::default(); 48],
            terrain_tools: [w2_sim::terrain_tools::TerrainToolAction::default(); 48],
            girder_variant: [0; 48],
            tool_loop_words: [[0; 4]; 48],
            tool_loop_volume: [0; 48],
            ammunition,
            ammo_pending: [false; 48],
            targets: [None; 48],
            strike_direction: [0; 48],
            cheat_shared: 0,
        }
    }

    ///The same selected index/presence pair is the sole selection authority.
    pub fn selected_profile(&self, slot: usize) -> Option<usize> {
        self.selection_present
            .get(slot)
            .copied()
            .filter(|present| *present)
            .map(|_| self.selected_weapons[slot])
    }

    ///Readonly full signed delay from the sole physical-ID table.
    pub fn weapon_delay(
        &self,
        id: w2_formats::game_weapon_dispatch::GameWeaponId,
        team: usize,
    ) -> Option<i32> {
        self.weapon_delays[id.index()].get(team).copied()
    }

    ///The same borrowed menu policy supplies human admission and readonly HUD.
    pub(in crate::hotseat_match) fn weapon_menu(
        &self,
        configuration: &CheckedHotseatSetup,
        team: usize,
    ) -> Result<inventory::menu::WeaponMenu, MovementSessionError> {
        inventory::menu::snapshot(
            &self.ammunition,
            &configuration.weapons,
            &self.weapon_delays,
            team,
        )
    }

    ///407420 saves the remembered-or-fallback physical selector before
    ///emitting its ordinary412 principal. Keep that order on the same cells;
    ///a rejected actor principal cannot invent a second memory or stock bank.
    pub(in crate::hotseat_match) fn restore_inventory_selection(
        &mut self,
        slot: usize,
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        services.actor(slot)?;
        let remembered = self.remembered_weapons[slot]
            .map(|id| {
                configuration
                    .weapons
                    .iter()
                    .position(|weapon| weapon.id == id)
                    .ok_or(MovementSessionError::Bounds(
                        "remembered physical capability",
                    ))
            })
            .transpose()?;
        let next = inventory::activation_profile(
            remembered,
            &self.ammunition,
            &configuration.weapons,
            &configuration.weapon_selection_words,
            slot / 8,
        )?;
        self.remembered_weapons[slot] = next.map(|index| configuration.weapons[index].id);
        self.selection_present[slot] = next.is_some();
        if let Some(next) = next {
            self.selected_weapons[slot] = next;
            self.apply_from(
                (
                    MatchCommand {
                        actor_slot: slot,
                        action: MatchAction::SelectWeapon(next),
                    },
                    inventory::selection::SelectionEntry::Activation,
                ),
                turn,
                services,
                terrain,
                resources,
                configuration,
            )?;
        }
        Ok(())
    }

    ///41d80b's virtual80(67) from the controlled idle actor. 4194f0 runs
    ///420060 with old mode65, the SAME lnk-then-aim entry an Aim press makes
    ///from idle; no aim, charge or fuse input is synthesized. The caller has
    ///already applied engine::idle_pose::weapon_out and owns the rope family.
    pub(in crate::hotseat_match) fn take_weapon_out(
        &mut self,
        services: &mut MovementMatchServices<'_, 48>,
        slot: usize,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        let physical = configuration
            .weapons
            .get(self.selected_weapons[slot])
            .ok_or(MovementSessionError::Bounds("idle weapon selection"))?
            .id
            .value();
        if physical == 32 {
            //420060's21c/240/23c writes, as the Teleport selection entry.
            self.shooting[slot].charge = 0;
            self.rope[slot].word_240 = 0;
            self.rope[slot].word_23c = 0;
        }
        aim_pose(services, slot, resources, physical, true)
    }

    ///Original41a9a0/411 copies the packed signed point and2b8 after the
    ///matching owner, controlled13c and2a0 guards. Readiness/selected family/
    ///shooting phase are human-producer constraints, absent from this receiver.
    ///The recovered4577f0 CPU producer always supplies zero2bc; other fourth
    ///words stay explicit unsupported input rather than being silently dropped.
    pub(in crate::hotseat_match) fn receive_cpu_target_packet(
        &mut self,
        slot: usize,
        actor: &PreparedControl,
        packet: [u32; 5],
    ) -> Result<bool, MovementSessionError> {
        if slot >= self.targets.len() {
            return Err(MovementSessionError::Bounds("CPU target actor slot"));
        }
        let words = actor.words();
        let entry = words.body.contact.landing.entry;
        if packet[0] != entry.word_134
            || packet[1] != entry.word_138
            || words.control.word_13c == 0
            || entry.word_2a0 != 0
        {
            return Ok(false);
        }
        if packet[4] != 0 {
            return Err(MovementSessionError::Bounds(
                "unrecovered CPU411 fourth word",
            ));
        }
        self.targets[slot] = Some(w2_sim::homing_weapons::WorldTarget::from_original_packet(
            packet[2],
        ));
        self.strike_direction[slot] = packet[3] as i32;
        Ok(true)
    }

    /// Preserve the original CPU411 admission/store result for committed
    /// view consumers. False packets still retain the original422 chronology.
    pub(in crate::hotseat_match) fn apply_cpu_target_from(
        &mut self,
        turn: &mut TurnState,
        slot: usize,
        actor: &PreparedControl,
        packet: [u32; 5],
        origin: inventory::selection::SelectionEntry,
    ) -> Result<bool, MovementSessionError> {
        if !matches!(turn.phase, TurnPhase::Active | TurnPhase::Retreat)
            || turn.active.map(physical_slot) != Some(slot)
            || actor.health().is_none_or(|health| health.current <= 0)
        {
            return Ok(false);
        }
        if origin != inventory::selection::SelectionEntry::Cpu {
            return Err(MovementSessionError::Bounds("CPU target input origin"));
        }
        self.record_manual_selection_input(turn, slot, actor, MatchAction::CpuTarget(packet));
        self.receive_cpu_target_packet(slot, actor, packet)
    }

    pub fn apply(
        &mut self,
        command: MatchCommand,
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        self.apply_from(
            (command, inventory::selection::SelectionEntry::Human),
            turn,
            services,
            terrain,
            resources,
            configuration,
        )
    }

    pub(in crate::hotseat_match) fn apply_from(
        &mut self,
        (command, entry): (MatchCommand, inventory::selection::SelectionEntry),
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        self.apply_status_from(
            (command, entry),
            turn,
            services,
            terrain,
            resources,
            configuration,
        )
        .map(|_| ())
    }

    pub(in crate::hotseat_match) fn apply_status_from(
        &mut self,
        (command, entry): (MatchCommand, inventory::selection::SelectionEntry),
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<Option<actor_draw::ActorStatus>, MovementSessionError> {
        let mut status_requested = false;
        let slot = command.actor_slot;
        let actor = *services.actor(slot)?;
        if !matches!(turn.phase, TurnPhase::Active | TurnPhase::Retreat)
            || turn.active.map(physical_slot) != Some(slot)
            || actor.health().is_none_or(|health| health.current <= 0)
        {
            return Ok(None);
        }
        if let MatchAction::CpuTarget(packet) = command.action {
            return self
                .apply_cpu_target_from(turn, slot, &actor, packet, entry)
                .map(|_| None);
        }
        self.record_manual_selection_input(turn, slot, &actor, command.action);
        let command = MatchCommand {
            action: command.action.pointer_as_aim(),
            ..command
        };
        if !self.selection_present[slot]
            && !matches!(
                command.action,
                MatchAction::Movement(_)
                    | MatchAction::SelectWeapon(_)
                    | MatchAction::CycleWeapon
                    | MatchAction::Cancel
                    | MatchAction::Skip
                    | MatchAction::Surrender
            )
        {
            return Ok(None);
        }
        //Normalize application cycling to the SAME explicit selection branch.
        //Its menu result is a physical ID; a profile index is resolved only
        //afterwards. Disabled/empty menus keep the current selection unchanged.
        let action = if command.action == MatchAction::CycleWeapon {
            let current = self
                .selected_profile(slot)
                .map(|index| {
                    configuration
                        .weapons
                        .get(index)
                        .map(|weapon| weapon.id)
                        .ok_or(MovementSessionError::Bounds(
                            "current match weapon selection",
                        ))
                })
                .transpose()?;
            let Some(id) = self.weapon_menu(configuration, slot / 8)?.next(current) else {
                return Ok(None);
            };
            let index = configuration
                .weapons
                .iter()
                .position(|weapon| weapon.id == id)
                .ok_or(MovementSessionError::Bounds("menu physical capability"))?;
            MatchAction::SelectWeapon(index)
        } else {
            command.action
        };
        let menu_admitted = if let MatchAction::SelectWeapon(index) = action {
            let id = configuration
                .weapons
                .get(index)
                .ok_or(MovementSessionError::Bounds("selected match weapon"))?
                .id;
            match entry {
                inventory::selection::SelectionEntry::Activation => true,
                inventory::selection::SelectionEntry::Cpu => self.ammunition[index][slot / 8] != 0,
                inventory::selection::SelectionEntry::Human => {
                    self.weapon_menu(configuration, slot / 8)?.selectable(id)
                }
            }
        } else {
            true
        };
        //TEAM412 runs before forwarding the actor principal. Its query word98
        //must survive later f00/140/signed258 refusal, but not its own22c,
        //stock, owner or414 gates. A human menu still owns delay admission.
        if let MatchAction::SelectWeapon(index) = action {
            if !menu_admitted
                || turn.controls_ended
                || self.inventory_active_worms[slot / 8]
                    != u32::from(turn.active.expect("checked owner").1)
                || actor.words().body.contact.landing.entry.word_22c != 0
                || actor.tools().roster_f00 != 0
                || self.ammunition[index][slot / 8] == 0
            {
                return Ok(None);
            }
            self.inventory_team_weapons[slot / 8] = configuration.weapons[index].id.value();
        }
        let mode = actor.words().body.contact.landing.entry.word_8c;
        let state = &mut self.shooting[slot];
        let selected = &mut self.selected_weapons[slot];
        let shooting_allowed = turn.phase == TurnPhase::Active;
        //The same live attached actor can select a targeted family before
        //422ef0; its ordinary standing-ready predicate does not apply.
        let attached_targeting = matches!(mode, 0x78..=0x7a);
        match action {
            MatchAction::SetQuantity(quantity) => {
                if (1..=5).contains(&quantity)
                    && fuse::quantity_selectable(configuration, *selected)
                    && shooting_allowed
                    && actor.words().body.contact.landing.entry.word_2a0 == 0
                    && matches!(
                        state.phase,
                        ShotPhase::Aiming | ShotPhase::Charging | ShotPhase::BeforeLaunch
                    )
                    && self.firearms[slot].can_change_weapon()
                    && self.melee[slot].can_change_weapon()
                    && self.terrain_tools[slot].can_change_weapon()
                    && self.mobility[slot].can_change_weapon()
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                {
                    //40f retains payload2 at298, capped only by positive16c.
                    //This is a human choice, not a selection/turn reset.
                    let requested = i32::from(quantity);
                    let stock = self.selected_quantity_16c[slot];
                    self.animal_actor[slot].quantity_298 = if stock > 0 {
                        requested.min(stock)
                    } else {
                        requested
                    };
                    status_requested = actor.words().control.word_13c != 0;
                }
            }
            MatchAction::SetFuse(fuse) => {
                //The original40e receiver retains payload2 at290. Its
                //keyboard producer's descriptor admission is checked before
                //recording; the receiver changes no charge/fuse deadline.
                if fuse < 5
                    && fuse::selectable(configuration, *selected)
                    && shooting_allowed
                    && actor.words().body.contact.landing.entry.word_2a0 == 0
                    && matches!(
                        state.phase,
                        ShotPhase::Aiming | ShotPhase::Charging | ShotPhase::BeforeLaunch
                    )
                    && self.firearms[slot].can_change_weapon()
                    && self.melee[slot].can_change_weapon()
                    && self.terrain_tools[slot].can_change_weapon()
                    && self.mobility[slot].can_change_weapon()
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                {
                    state.fuse = fuse;
                    status_requested = actor.words().control.word_13c != 0;
                }
            }
            MatchAction::SetBounce(high) => {
                //Only the retained294 choice changes. Shared owner/health/
                //turn guards above still apply; no input/launch/debit follows.
                if shooting_allowed
                    && matches!(mode, 0x65..=0x69)
                    && ready(&actor)
                    && actor.words().body.contact.landing.entry.word_2a0 == 0
                    && self.firearms[slot].can_change_weapon()
                    && self.melee[slot].can_change_weapon()
                    && self.terrain_tools[slot].can_change_weapon()
                    && self.mobility[slot].can_change_weapon()
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                {
                    let admitted = bounce::selectable(configuration, *selected);
                    bounce::set(state, admitted, high);
                    status_requested = admitted && actor.words().control.word_13c != 0;
                }
            }
            MatchAction::SetGirderVariant(variant) => {
                if !shooting_allowed
                    || state.phase != ShotPhase::Aiming
                    || !self.terrain_tools[slot].can_change_weapon()
                    || configuration.weapons[*selected].id.value() != 27
                    || self.ammunition[*selected][slot / 8] == 0
                    || w2_sim::terrain_tools::GirderVariant::checked(variant, 18).is_none()
                {
                    return Err(MovementSessionError::Bounds("Girder orientation context"));
                }
                self.girder_variant[slot] = variant;
            }
            MatchAction::SetStrikeDirection(direction) => {
                if !matches!(direction, -1 | 1)
                    || configuration.weapons[*selected].strike.is_none()
                    || !(shooting_allowed || attached_targeting)
                    || state.phase != ShotPhase::Aiming
                    || !(ready(&actor) || attached_targeting)
                {
                    return Err(MovementSessionError::Bounds("strike direction admission"));
                }
                self.strike_direction[slot] = direction;
            }
            MatchAction::SetTarget(target) => {
                let bounds = resources.terrain.mask().layout();
                if !(shooting_allowed || attached_targeting)
                    || state.phase != ShotPhase::Aiming
                    || (configuration.weapons[*selected].id.value() == 27
                        && !self.terrain_tools[slot].can_change_weapon())
                    || (!matches!(configuration.weapons[*selected].id.value(), 2 | 4 | 8 | 48)
                        && configuration.weapons[*selected].strike.is_none()
                        && configuration.weapons[*selected].id.value() != 27)
                    || !inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                    || (entry != inventory::selection::SelectionEntry::Cpu
                        && w2_sim::homing_weapons::WorldTarget::checked(
                            target.point(),
                            bounds.width(),
                            bounds.height(),
                        ) != Some(target))
                {
                    return Err(MovementSessionError::Bounds(
                        "match target context or world bounds",
                    ));
                }
                self.targets[slot] = Some(target);
                // 41b8a6 copies the target packet's nonzero2b8. MB Bomb and
                // Donkey have no horizontal carrier and offer no direction
                // control, yet their carrier only retires once moving: +1.
                if configuration.weapons[*selected]
                    .strike
                    .is_some_and(|strike| strike.carrier.horizontal_percent == 0)
                    && self.strike_direction[slot] == 0
                {
                    self.strike_direction[slot] = 1;
                }
            }
            MatchAction::Movement(tag) => {
                // Original movement from a weapon pose first returns to idle.
                // Action phases68..6b ignore locomotion rather than cancelling
                // an accepted shot. Facing-only edges retain their own guards.
                if mode == 0x67 && matches!(tag, 0x3ff | 0x400 | 0x405 | 0x406) {
                    enter_idle(&self.surrendered, services, slot, resources)?;
                }
                if matches!(mode, 0x68..=0x6e | 0x71) && !matches!(tag, 0x403 | 0x404) {
                    return Ok(None);
                }
                services.apply_input(slot, terrain, tag)?;
            }
            MatchAction::SelectWeapon(weapon) => {
                if weapon >= configuration.weapons.len() {
                    return Err(MovementSessionError::Bounds("selected match weapon"));
                }
                if entry == inventory::selection::SelectionEntry::Activation {
                    //407420 sends412 with payloadword3=0.422ae0 stores the
                    //principal after these four native guards, before testing
                    //that flag for any aim/provider refresh at422c04.
                    if inventory::selection::principal_admitted(
                        &actor,
                        self.animal_actor[slot].uses_258 as i32,
                    ) {
                        inventory::selection::retain_principal(
                            &mut self.animal_actor[slot],
                            &mut self.selected_quantity_16c[slot],
                            &mut self.rope[slot].word_23c,
                            self.ammunition[weapon][slot / 8],
                            inventory::selection::SelectionDescriptor {
                                physical: configuration.weapons[weapon].id.value(),
                                bounded_quantity: inventory::selection::bounded_quantity(
                                    configuration.weapons[weapon].id,
                                ),
                                action_limit: configuration.weapon_action_limits
                                    [configuration.weapons[weapon].id.index()],
                            },
                        );
                    }
                    return Ok(None);
                }
                if menu_admitted
                    && shooting_allowed
                    && state.phase == ShotPhase::Aiming
                    && inventory::selection::principal_admitted(
                        &actor,
                        self.animal_actor[slot].uses_258 as i32,
                    )
                    && actor.words().body.contact.landing.entry.word_2a0 == 0
                    && self.firearms[slot].can_change_weapon()
                    && self.melee[slot].can_change_weapon()
                    && self.terrain_tools[slot].can_change_weapon()
                    && self.mobility[slot].can_change_weapon()
                {
                    inventory::selection::remember(
                        &mut self.remembered_weapons[slot],
                        configuration.weapons[weapon].id,
                        self.ammunition[weapon][slot / 8],
                        configuration.weapon_selection_words
                            [configuration.weapons[weapon].id.index()],
                    );
                    inventory::select(selected, state, &configuration.weapons, weapon)?;
                    self.selection_present[slot] = true;
                    //Team412 (0x4084cd) clamps its retained cursor with
                    //0x412740 when the selected physical weapon is Girder.
                    if configuration.weapons[weapon].id.value() == 27
                        && let Some(target) = self.targets[slot]
                        && let Some(variant) = w2_sim::terrain_tools::GirderVariant::checked(
                            self.girder_variant[slot],
                            18,
                        )
                        && let Ok(image) = resources.girder_image(variant)
                    {
                        let point = target.point();
                        let [x, y] = w2_sim::terrain_tools::clamp_girder_cursor(
                            [point.x, point.y],
                            image.size(),
                        );
                        let bounds = resources.terrain.mask().layout();
                        if let Some(clamped) = w2_sim::homing_weapons::WorldTarget::checked(
                            w2_sim::ground_step::GroundPosition { x, y },
                            bounds.width(),
                            bounds.height(),
                        ) {
                            self.targets[slot] = Some(clamped);
                        }
                    }
                    inventory::selection::retain_principal(
                        &mut self.animal_actor[slot],
                        &mut self.selected_quantity_16c[slot],
                        &mut self.rope[slot].word_23c,
                        self.ammunition[weapon][slot / 8],
                        inventory::selection::SelectionDescriptor {
                            physical: configuration.weapons[weapon].id.value(),
                            bounded_quantity: inventory::selection::bounded_quantity(
                                configuration.weapons[weapon].id,
                            ),
                            action_limit: configuration.weapon_action_limits
                                [configuration.weapons[weapon].id.index()],
                        },
                    );
                    if configuration.weapons[weapon].id.value() == 47
                        || self.animal_actor[slot].selected_168 == 47
                    {
                        self.animal_actor[slot].selected_168 =
                            if configuration.weapons[weapon].id.value() == 47
                                && self.ammunition[weapon][slot / 8] != 0
                            {
                                47
                            } else {
                                0
                            };
                        if configuration.weapons[weapon].id.value() == 47 {
                            self.animal_actor[slot].limit_25c = configuration.nuclear.actions;
                        }
                    }
                    if let Some(tool) = configuration.weapons[weapon].terrain_tool {
                        self.animal_actor[slot].selected_168 = tool.behavior.id().raw();
                    }
                    if mode == 0x67
                        && configuration.weapons[weapon].rope.is_none()
                        && !matches!(configuration.weapons[weapon].id.value(), 30 | 31)
                    {
                        if configuration.weapons[weapon].id.value() == 32 {
                            state.charge = 0;
                            self.rope[slot].word_240 = 0;
                            self.rope[slot].word_23c = 0;
                        }
                        aim_pose(
                            services,
                            slot,
                            resources,
                            configuration.weapons[weapon].id.value(),
                            false,
                        )?;
                    }
                    //0x422c04's refresh arm ends with 0x419470 clearing the
                    //cursor target300. It needs descriptor64, controlled13c,
                    //input260 and mode65/67; the admitted input prefix normally
                    //cleared300 earlier in this same accepted command.
                    status_requested = configuration.weapon_discriminators
                        [configuration.weapons[weapon].id.index()][0]
                        != 0
                        && actor.words().control.word_13c != 0
                        && self.animal_actor[slot].input_260 != 0;
                    if matches!(mode, 0x65 | 0x67)
                        && configuration.weapon_discriminators
                            [configuration.weapons[weapon].id.index()][0]
                            != 0
                        && actor.words().control.word_13c != 0
                        && self.animal_actor[slot].input_260 != 0
                    {
                        self.actor_draw[slot].target_cursor_300 = 0;
                    }
                }
            }
            MatchAction::Aim { up, down }
                if shooting_allowed && matches!(mode, 0x65..=0x67) && ready(&actor) =>
            {
                if up != down {
                    if let Some(profile) = configuration.weapons[*selected].melee {
                        let mut common = *actor.common();
                        state.aim = profile
                            .id()
                            .adjust_aim(state.aim, up, down, &mut common)
                            .map_err(|_| MovementSessionError::Bounds("melee held aim"))?;
                        services.set_common(slot, common)?;
                    } else {
                        state.aim(up, down);
                        state.aim = selected_aim(configuration.weapons[*selected], state.aim);
                    }
                    if mode != 0x67 {
                        aim_pose(
                            services,
                            slot,
                            resources,
                            configuration.weapons[*selected].id.value(),
                            mode == 0x65,
                        )?;
                    }
                    services.set_match_phase(slot, state.aim as u32)?;
                }
            }
            MatchAction::CycleFuse if shooting_allowed && state.phase == ShotPhase::Aiming => {
                if fuse::selectable(configuration, *selected) {
                    state.fuse = (state.fuse + 1) % 5;
                    status_requested = actor.words().control.word_13c != 0;
                }
            }
            MatchAction::BeginCharge
                if shooting_allowed
                    && ready(&actor)
                    && matches!(mode, 0x65..=0x67)
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                    && (!matches!(configuration.weapons[*selected].id.value(), 2 | 4 | 8 | 48)
                        || self.targets[slot].is_some()) =>
            {
                if state.phase != ShotPhase::Aiming {
                    return Ok(None);
                }
                if inventory::utility_action::UtilityAction::from_physical(
                    configuration.weapons[*selected].id.value(),
                )
                .is_some()
                {
                    //The normal engine's borrowed class4 receiver owns Fire.
                    //Never fall through to class1 charge/voice/projectile work.
                    return Ok(None);
                }
                state.aim = selected_aim(configuration.weapons[*selected], state.aim);
                if mode != 0x67 {
                    aim_pose(
                        services,
                        slot,
                        resources,
                        configuration.weapons[*selected].id.value(),
                        mode == 0x65,
                    )?;
                }
                if let Some(profile) = configuration.weapons[*selected].firearm {
                    if !self.firearms[slot].begin(profile) {
                        return Ok(None);
                    }
                    let before = if profile.id == w2_sim::firearms::FirearmId::Shotgun {
                        0x18c
                    } else {
                        profile.aim_resource()
                    };
                    let pose = resources
                        .pose(before, state.aim as u32)
                        .map_err(|_| MovementSessionError::Bounds("firearm prefire sprite"))?;
                    services.enter_match_pose(slot, 0x69, true, &[pose])?;
                    return Ok(None);
                }
                if let Some(profile) = configuration.weapons[*selected].melee {
                    if !self.melee[slot].begin(configuration.weapons[*selected].melee_actions) {
                        return Ok(None);
                    }
                    if let Some(cue) = profile.id().before_bank_cue() {
                        services.emit_match_queued_cue(slot, cue, 3, true)?;
                    }
                    let before_phase =
                        if matches!(profile.id(), w2_sim::melee::MeleeId::BaseballBat) {
                            state.aim as u32
                        } else {
                            0
                        };
                    let poses = profile
                        .id()
                        .before_resource()
                        .map(|resource| {
                            resources
                                .pose(resource, before_phase)
                                .map_err(|_| MovementSessionError::Bounds("melee before sprite"))
                        })
                        .transpose()?
                        .into_iter()
                        .collect::<Vec<_>>();
                    services.enter_match_pose(slot, 0x69, profile.id().before_clears(), &poses)?;
                    return Ok(None);
                }
                if !uses_generic_shooting(configuration.weapons[*selected]) {
                    return Ok(None);
                }
                let cue = services.with_random(|random| {
                    Ok::<_, MovementSessionError>(state.begin_with_voice(
                        configuration.weapons[*selected].fixed_power_percent,
                        random,
                    ))
                })?;
                if let Some(cue) = cue {
                    services.emit_match_voice(slot, cue)?;
                }
                if state.phase == ShotPhase::BeforeLaunch {
                    prefire_pose(
                        services,
                        slot,
                        resources,
                        configuration.weapons[*selected].id.value(),
                        state.aim,
                    )?;
                } else {
                    services.enter_match_pose(slot, phase_mode(state.phase), false, &[])?;
                }
                //423490 class1, after its voice and69/68 entry (42366c):
                //subtype2 ThrowPowerup28, subtypes3/7 RocketPowerup2a through
                //41d050, replacing the actor's retained314 sound.
                if let Some([powerup, _]) =
                    class1_launch_cues(configuration, configuration.weapons[*selected].id.value())
                {
                    services.emit_match_tool_cue(slot, powerup)?;
                }
            }
            MatchAction::ReleaseFire
                if shooting_allowed && uses_generic_shooting(configuration.weapons[*selected]) =>
            {
                if state.release() {
                    prefire_pose(
                        services,
                        slot,
                        resources,
                        configuration.weapons[*selected].id.value(),
                        state.aim,
                    )?;
                }
            }
            MatchAction::Cancel => {
                let was_charging = state.phase == ShotPhase::Charging;
                state.cancel();
                if was_charging {
                    services.enter_match_pose(slot, 0x67, false, &[])?;
                }
                services.set_common(
                    slot,
                    w2_sim::movement_common::CommonControlWords {
                        word_1c4: 0,
                        word_1c8: 0,
                        word_1d0: 0,
                        ..*services.actor(slot)?.common()
                    },
                )?;
            }
            MatchAction::Skip | MatchAction::Surrender => {
                if command.action == MatchAction::Surrender {
                    inventory::utility::surrender(&mut self.surrendered, (slot / 8 + 1) as u32)?;
                }
                if self.selection_present[slot]
                    && configuration.weapons[*selected].firearm.is_some()
                {
                    self.firearms[slot].interrupt();
                    self.firearm_loop[slot] = false;
                    self.finish_ammunition(slot);
                    if matches!(mode, 0x67..=0x6b) {
                        enter_idle(&self.surrendered, services, slot, resources)?;
                    }
                }
                if self.selection_present[slot]
                    && configuration.weapons[self.selected_weapons[slot]]
                        .melee
                        .is_some()
                {
                    self.melee[slot].interrupt();
                    self.finish_ammunition(slot);
                    if matches!(mode, 0x67..=0x6b) {
                        enter_idle(&self.surrendered, services, slot, resources)?;
                    }
                }
                //409 ->439210 ->416 clears this team's actual retained
                //active-worm word; it does not discard per-worm selection.
                inventory::selection::retain_active_worm(
                    &mut self.inventory_active_worms,
                    (slot / 8 + 1) as u32,
                    0,
                )?;
                turn.skip();
            }
            _ => {}
        }
        Ok(status_requested
            .then(|| self.actor_status(configuration, slot))
            .flatten())
    }

    /// Returns a pending constructor packet. The caller dispatches it after
    /// physical entity controls, before the deferred projectile event stage.
    pub fn control(
        &mut self,
        slot: usize,
        actor: &mut PreparedControl,
        random: &mut GameRandomStreams,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<ControlVisit, MovementSessionError> {
        if !self.selection_present[slot] {
            return Ok((false, None, false));
        }
        let mode = actor.words().body.contact.landing.entry.word_8c;
        if !matches!(mode, 0x67..=0x6b) {
            return Ok((false, None, false));
        }
        if !uses_generic_shooting(configuration.weapons[self.selected_weapons[slot]]) {
            return Ok((true, None, false));
        }
        let state = &mut self.shooting[slot];
        let previous = state.phase;
        let weapon = self.selected_weapons[slot];
        let raw_weapon = configuration.weapons[weapon].id.value();
        let landing = actor.words().body.contact.landing;
        let effect = state.advance_weapon(
            raw_weapon,
            self.targets[slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            landing.position,
            actor.words().body.contact.word_1a0 as i32,
            [landing.entry.word_134, landing.entry.word_138],
            random,
        );
        if state.phase != previous {
            let target = if effect == ShotEffect::Finished {
                0x65
            } else {
                phase_mode(state.phase)
            };
            let (clear, poses) = if effect == ShotEffect::Finished {
                super::engine::idle_pose::entry(actor, &self.surrendered, resources)?
            } else if state.phase == ShotPhase::AfterLaunch
                && matches!(raw_weapon, 5..=8 | 33 | 34 | 37)
            {
                (
                    true,
                    vec![
                        resources
                            .pose(0x87, actor.words().provider.current.phase_c)
                            .map_err(|_| MovementSessionError::Bounds("grenade throw sprite"))?,
                    ],
                )
            } else {
                (false, Vec::new())
            };
            actor
                .enter_match_pose(target, clear, &poses)
                .map_err(|error| MovementSessionError::Actor { slot, error })?;
            if state.phase == ShotPhase::BeforeLaunch {
                let pose = aim_resources(raw_weapon).1;
                if actor.words().provider.current.resource_8 == pose {
                    actor.set_match_phase(state.aim as u32);
                } else {
                    let pose = resources
                        .pose(pose, state.aim as u32)
                        .map_err(|_| MovementSessionError::Bounds("weapon prefire sprite"))?;
                    actor
                        .enter_match_pose(0x69, true, &[pose])
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                }
            }
        }
        match effect {
            ShotEffect::Launch(packet) => {
                //423b70 class1 after its411fb0 launch: subtype2 queues
                //ThrowRelease29, subtypes3/7 RocketRelease2b (45c000 priority3,
                //unity words), then41d090 stops the retained314 powerup.
                if let Some([_, release]) = class1_launch_cues(configuration, raw_weapon) {
                    actor
                        .emit_match_effect_kind(release, 3)
                        .and_then(|()| actor.emit_match_tool_stop())
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                }
                self.ammo_pending[slot] = true;
                Ok((true, Some((weapon, packet)), false))
            }
            ShotEffect::Finished => {
                self.finish_ammunition(slot);
                Ok((true, None, true))
            }
            ShotEffect::None => Ok((true, None, false)),
        }
    }

    ///Rearm the per-action tool continuations at the actual team activation,
    ///after the active worm's selection is restored. A prior416/Skip may have
    ///retired them. Every worm of the team is rearmed here, so one a later
    ///manual41e hands the turn to has no spent action from an earlier turn
    ///(#59); 41e itself rearms nothing. Its416 ends a part-used action
    ///instead (`retire_between_actions`). No turn/delay/random state is
    ///resampled here.
    pub(in crate::hotseat_match) fn rearm_turn_actions(
        &mut self,
        slot: usize,
        configuration: &CheckedHotseatSetup,
        mobility_installed: bool,
    ) {
        let team = slot / 8 * 8;
        for worm in team..team + 8 {
            self.firearms[worm] = w2_sim::firearms::FirearmAction::default();
            self.firearm_loop[worm] = false;
            self.melee[worm] = w2_sim::melee::MeleeAction::default();
            self.terrain_tools[worm] = w2_sim::terrain_tools::TerrainToolAction::default();
            if mobility_installed {
                self.mobility[worm].reset_turn();
            }
        }
        if mobility_installed
            && let Some(index) = self.selected_profile(slot)
            && configuration.weapons[index].terrain_tool.is_none()
            && configuration.weapons[index].id.value() != 47
        {
            self.animal_actor[slot].selected_168 = if self.ammunition[index][slot / 8] != 0 {
                configuration.weapons[index].id.value()
            } else {
                0
            };
        }
    }

    ///Actor416 (41baef) tests actor258, which423490 increments on every
    ///Fire and419480 zeroes once the action completes. The firearm, melee
    ///and terrain-tool continuations keep that count as `actions_used`, so
    ///an action waiting for its next trigger (the Shotgun's second shot) is
    ///258 != 0: 416 then sends425 and the shot is acknowledged. Retire it
    ///here so that this worm's later416 sends no second425. A CPU that
    ///changes worm between Shotgun shots (41e/407500) thus ends its turn, as
    ///the original does, instead of the next worm firing two more (#106).
    pub(in crate::hotseat_match) fn retire_between_actions(&mut self, slot: usize) -> bool {
        use w2_sim::{firearms::FirearmPhase, melee::MeleePhase, terrain_tools::TerrainToolPhase};
        let mut used = false;
        if self.firearms[slot].phase == FirearmPhase::Aiming && self.firearms[slot].actions_used > 0
        {
            self.firearms[slot].interrupt();
            self.firearm_loop[slot] = false;
            used = true;
        }
        if self.melee[slot].phase == MeleePhase::Aiming && self.melee[slot].actions_used > 0 {
            self.melee[slot].interrupt();
            used = true;
        }
        if self.terrain_tools[slot].phase == TerrainToolPhase::Aiming
            && self.terrain_tools[slot].actions_used > 0
        {
            self.terrain_tools[slot].interrupt();
            used = true;
        }
        used
    }

    pub(super) fn finish_ammunition(&mut self, slot: usize) {
        if self.ammo_pending[slot] {
            //4095f0 debits TEAM98 even if a later actor selection principal
            //refused that selector. Keep physical and prepared indices distinct.
            let physical = self.inventory_team_weapons[slot / 8] as usize;
            if let Some(index) = self
                .inventory_physical_profiles
                .get(physical)
                .copied()
                .flatten()
            {
                inventory::finish(
                    &mut self.ammunition[index][slot / 8],
                    &mut self.ammo_pending[slot],
                );
            } else {
                //Physical0 has no usable prepared stock; the acknowledgement
                //still consumes its arm. Positive team selectors are checked.
                self.ammo_pending[slot] = false;
            }
        }
    }

    ///TEAM407e67/424's immediate herd-member arm: 415cc0(team, TEAM98, -1)
    ///beside the shared pending word. The same physical/profile resolution as
    ///4095f0; unlimited negative stock is unchanged by `inventory::adjust`.
    pub(super) fn debit_herd_member(&mut self, slot: usize) {
        let physical = self.inventory_team_weapons[slot / 8] as usize;
        if let Some(index) = self
            .inventory_physical_profiles
            .get(physical)
            .copied()
            .flatten()
        {
            inventory::adjust(&mut self.ammunition[index][slot / 8], -1);
        }
    }
}

///Original class1 (descriptor64==1) powerup/release pair by descriptor68.
///Subtypes1/4 (firearm loops) and5/6 have their own existing producers.
fn class1_launch_cues(configuration: &CheckedHotseatSetup, raw: u32) -> Option<[u32; 2]> {
    let [class, subtype, _] = *configuration.weapon_discriminators.get(raw as usize)?;
    match (class, subtype) {
        (1, 2) => Some([0x28, 0x29]),
        (1, 3 | 7) => Some([0x2a, 0x2b]),
        _ => None,
    }
}

///4194f0 entry into65 from a weapon mode, including41fd10's table row.
fn enter_idle(
    surrendered: &[u32; 6],
    services: &mut MovementMatchServices<'_, 48>,
    slot: usize,
    resources: &PreparedMatchResources,
) -> Result<(), MovementSessionError> {
    let (clear, poses) =
        super::engine::idle_pose::entry(services.actor(slot)?, surrendered, resources)?;
    services.enter_match_pose(slot, 0x65, clear, &poses)
}

/// Each prepared family owns its action controller. Only ordinary ballistic
/// weapons (including the Petrol carrier) and Holy Grenade use this shared
/// charge/launch state machine. A fire payload does not own an actor controller.
fn uses_generic_shooting(weapon: MatchWeapon) -> bool {
    !matches!(weapon.id.value(), 45..=47)
        && weapon.firearm.is_none()
        && weapon.melee.is_none()
        && weapon.animal.is_none()
        && weapon.mobility.is_none()
        && weapon.rope.is_none()
        && weapon.strike.is_none()
        && weapon.terrain_tool.is_none()
        && weapon.placed.is_none_or(|settings| {
            settings.family == w2_sim::placed_explosives::PlacedFamily::HolyGrenade
        })
}

pub(crate) fn physical_slot((team, worm): (u8, u8)) -> usize {
    usize::from(team - 1) * 8 + usize::from(worm - 1)
}

pub(crate) fn ready(actor: &PreparedControl) -> bool {
    let body = actor.words().body;
    body.contact.landing.velocity_x == 0
        && body.contact.landing.entry.velocity_y == 0
        && body.word_f8 == 0
        && body.word_fc == 0
        && body.word_100 == 0
}

pub(super) const fn animal_aim_resource(physical: u32) -> Option<u32> {
    match physical {
        19 | 20 => Some(0xf1),
        35 => Some(0x103),
        41 => Some(0xeb),
        42 => Some(0xfd),
        43 => Some(0xf7),
        _ => None,
    }
}
