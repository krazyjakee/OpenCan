//! Logical controls consumed inside the existing accepted movement transaction.

pub(super) mod actor_draw;
mod apply;
pub(super) mod bounce;
pub(super) mod fuse;
pub(super) mod inventory;
mod lifecycle;
mod poses;
mod selection;

use poses::selected_aim;

/// The aim `weapon` can actually hold nearest `aim`: its own positions
/// (Kamikaze's eighth turns, the Blow Torch's three) and limits (Bat, Mortar).
pub(in crate::hotseat_match) fn reachable_aim(weapon: MatchWeapon, aim: i32) -> i32 {
    selected_aim(weapon, aim.clamp(0, 0x10000))
}

use super::{CheckedHotseatSetup, MatchWeapon, PreparedMatchResources};
use w2_sim::hotseat_match::ShootingState;
use w2_sim::worm_movement::{MovementMatchServices, MovementSessionError, PreparedControl};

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
