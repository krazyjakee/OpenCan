//! Immediate operations on the enclosing normal MatchCore transaction.
//! No implementation may defer a contact, terrain change or terminal blast.

use super::super::melee_host::NormalMeleeContext;
use w2_sim::melee::{
    DragonBallTask, KamikazeAction, MeleeProfile, fire_punch_erase_position, kamikaze_direction,
    kamikaze_entry_position, kamikaze_next_position, visit_contacts,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct MeleeActorView {
    pub position: [i32; 2],
    pub velocity: [i32; 2],
    pub facing: i32,
    pub aim: i32,
    pub active: bool,
    pub provider_resource: u32,
    /// The same roster cell read by415bf0, not another damage accumulator.
    pub pending_damage: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct MeleeEnvironment {
    pub forced_borders: bool,
    /// Effective context9dbc, loaded from raw LND scalar16; forced borders
    /// overwrite that context word with1 during4403e0 initialization.
    pub clamp_top: bool,
    pub special_1140: bool,
    pub waterline: i32,
    pub horizontal_limits: [i32; 2],
}

impl MeleeEnvironment {
    /// Ordinary session environment from cached4403e0 and the published
    /// terrain source binding. These are session9dc0/9dc4 fixed words, not
    /// image extents or terrain border-strip coordinates. Waterline comes
    /// from the existing authoritative movement environment.
    pub(in crate::hotseat_match) const fn normal(
        forced_borders: bool,
        landscape_scalar: u32,
        waterline: i32,
    ) -> Self {
        let clamp_top = forced_borders || landscape_scalar != 0;
        Self {
            forced_borders,
            clamp_top,
            special_1140: false,
            waterline,
            horizontal_limits: if clamp_top {
                [0x20000, 0x77e0000]
            } else {
                [0xf8020000u32 as i32, 0xf7e0000]
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum MeleeMask {
    PunchUp,
    KamikazeCardinal,
    KamikazeDiagonal,
}

impl MeleeMask {
    pub(in crate::hotseat_match) const ALL: [Self; 3] = [
        Self::PunchUp,
        Self::KamikazeCardinal,
        Self::KamikazeDiagonal,
    ];

    /// Cached4403e0's actual416460 Masks.IMG holder arguments. The common
    /// resource owner uses its existing checked footprint crop/offset reader.
    pub(in crate::hotseat_match) const fn atlas_crop(self) -> [u16; 4] {
        match self {
            Self::PunchUp => [200, 3, 219, 26],
            Self::KamikazeCardinal => [136, 8, 155, 27],
            Self::KamikazeDiagonal => [165, 6, 188, 29],
        }
    }

    pub(in crate::hotseat_match) const fn atlas_origin(self) -> [i32; 2] {
        match self {
            Self::PunchUp => [209, 17],
            Self::KamikazeCardinal => [145, 19],
            Self::KamikazeDiagonal => [176, 17],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum ActorVisit {
    Continuing,
    After,
    Drowning,
    Removed,
}

impl ActorVisit {
    ///41d3c0 returns immediately when421480 returns zero. In particular, a
    /// new water83 entry must not run another reconciliation/principal now.
    pub(in crate::hotseat_match) const fn continues_suffix(self) -> bool {
        matches!(self, Self::Continuing | Self::After)
    }
}

/// Called by the actual factory immediately after shared entry6c/6d.
/// The caller has already checked the profile and owns action/ammo rollback.
pub(in crate::hotseat_match::engine) fn enter_actor(
    world: &mut NormalMeleeContext<'_, '_>,
    source: u32,
    profile: MeleeProfile,
) -> Result<(), String> {
    let actor = world.actor_view(source)?;
    match profile {
        MeleeProfile::FirePunch(profile) => {
            world.pose(source, 0x6c, 0x151, true)?;
            world.velocity(source, profile.launch_velocity())?;
            punch_erase(world, source)?;
        }
        MeleeProfile::Kamikaze(_) => {
            let environment = world.environment();
            if !environment.special_1140 {
                let resource =
                    0x83i32.wrapping_sub(actor.aim.wrapping_mul(4).wrapping_add(0x8000) >> 16);
                world.pose(source, 0x6d, resource as u32, true)?;
            }
            let direction = profile
                .packet_direction(actor.aim, actor.facing)
                .expect("checked normal melee aim and facing");
            world.position(
                source,
                kamikaze_entry_position(
                    actor.position,
                    environment.forced_borders,
                    environment.clamp_top,
                ),
            )?;
            world.velocity(source, direction)?;
            world.angular_velocity(source, 0)?;
            // The shared factory also sets context30c4=1; this is a match
            // context mutation owned by ROOT, not private melee state.
        }
        _ => {}
    }
    Ok(())
}

fn punch_erase(world: &mut NormalMeleeContext<'_, '_>, source: u32) -> Result<(), String> {
    let actor = world.actor_view(source)?;
    if let Some(pixel) = fire_punch_erase_position(actor.position, actor.velocity) {
        world.erase(MeleeMask::PunchUp, pixel)?;
    }
    Ok(())
}

/// Exactly one principal at its existing physical actor/control visit, after
/// the shared prefix. The common owner performs its suffix only when the
/// returned continuation permits it, preserving421480's early return.
pub(in crate::hotseat_match::engine) fn visit_actor(
    world: &mut NormalMeleeContext<'_, '_>,
    source: u32,
    profile: MeleeProfile,
    kamikaze: &mut KamikazeAction,
) -> Result<ActorVisit, String> {
    match profile {
        MeleeProfile::FirePunch(profile) => {
            world.actor_update(source)?;
            let actor = world.actor_view(source)?;
            if actor.velocity[1] >= 0 && actor.provider_resource != 0x152 {
                world.pose(source, 0x6c, 0x152, true)?;
            }
            let result = if !actor.active {
                //420a90 appends153 without clearing the current provider.
                world.pose(source, 0x6a, 0x153, false)?;
                ActorVisit::After
            } else {
                if actor.velocity[1] < 0 {
                    world.trail(source, actor.position, true)?;
                    let spec = profile
                        .contact(actor.position, actor.facing)
                        .expect("checked Fire Punch geometry");
                    visit_contacts(world, source, spec)?;
                }
                ActorVisit::Continuing
            };
            //4210b0 rereads both position and velocity after426/entry work.
            punch_erase(world, source)?;
            Ok(result)
        }
        MeleeProfile::Kamikaze(profile) => {
            let actor = world.actor_view(source)?;
            let direction = kamikaze_direction(
                MeleeProfile::Kamikaze(profile)
                    .packet_direction(actor.aim, actor.facing)
                    .expect("checked normal melee aim and facing"),
            );
            let old = actor.position.map(|value| value & !0xffff);
            world.actor_update(source)?;
            let mask = if direction.iter().all(|value| value.wrapping_abs() >= 0x1999) {
                MeleeMask::KamikazeDiagonal
            } else {
                MeleeMask::KamikazeCardinal
            };
            let pixel = old.map(|value| value >> 16);
            if kamikaze.advance_dig() {
                world.erase(mask, pixel)?;
            }
            let mut stopped = world.overlaps(mask, pixel)?;
            let next = kamikaze_next_position(old, direction);
            world.position(source, next)?;
            let environment = world.environment();
            if !environment.special_1140 {
                let spec = profile
                    .contact(next, actor.facing)
                    .expect("checked Kamikaze geometry");
                visit_contacts(world, source, spec)?;
            }
            stopped |= next[0] < (-512 << 16) || next[0] > (2432 << 16) || next[1] < (-512 << 16);
            stopped |= world.water(next.map(|value| value >> 16))?;
            world.trail(source, next, false)?;
            if next[1] >> 16 >= world.environment().waterline {
                world.velocity(source, direction.map(|value| value.wrapping_mul(16)))?;
                // Entry83 owns the actual water provider; resource0 means no
                // melee override of that common death entry's provider.
                world.pose(source, 0x83, 0, false)?;
                return Ok(ActorVisit::Drowning);
            }
            if !stopped
                && world.actor_view(source)?.pending_damage == 0
                && !world.environment().special_1140
            {
                return Ok(ActorVisit::Continuing);
            }
            let power = if world.environment().special_1140 {
                100
            } else {
                profile.blast_power
            };
            world.blast(next, power)?;
            world.eliminate_actor(source)?;
            Ok(ActorVisit::Removed)
        }
        _ => Ok(ActorVisit::After),
    }
}

/// Called by the same ordered child registry as normal projectiles. Returns
/// false to remove exactly this task's physical slot, preserving registry order.
pub(in crate::hotseat_match::engine) fn visit_dragon_ball(
    world: &mut NormalMeleeContext<'_, '_>,
    source: u32,
    task: &mut DragonBallTask,
) -> Result<bool, String> {
    if !task.begin_visit()
        || task.visit_contact(world, source)?
        || world.solid(task.position.map(|value| value >> 16))?
    {
        world.dragon_terminal_effect(source, task.position)?;
        return Ok(false);
    }
    let limits = world.environment().horizontal_limits;
    if task.beyond_horizontal_limit(limits[0], limits[1]) {
        return Ok(false);
    }
    if world.water(task.position.map(|value| value >> 16))? {
        world.dragon_water_sound(source)?;
        return Ok(false);
    }
    world.dragon_update(source, task.position)?;
    Ok(true)
}
