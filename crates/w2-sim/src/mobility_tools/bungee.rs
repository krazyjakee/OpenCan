use super::world::BungeeStateWorld;
use crate::fixed_word::fixed_mul;

/// Newly admitted original actor1d4/1d8 cells. Movement and collision remain
///owned by the actual actor; there is no copied rope body or integration loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BungeeState {
    pub rest_1d4: i32,
    pub spring_1d8: i32,
}

impl Default for BungeeState {
    fn default() -> Self {
        Self {
            rest_1d4: 0x800000,
            spring_1d8: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BungeeActivation {
    Unchanged,
    ReturnedIdle,
    Activated,
}

///422160 is strictly the kind4/subkind6 off-edge operation. It does not cast
///a rope ray, create an anchor task or run Ninja Rope's refire mechanism.
///Normal hosts lend individual cells from the same control slot.
pub fn activate_bungee_retained<W: BungeeStateWorld>(
    world: &mut W,
    source: usize,
    kind: u32,
    subkind: u32,
) -> Result<BungeeActivation, W::Error> {
    let actor = world.view(source)?;
    if actor.word_168 == 0
        || actor.word_13c == 0
        || actor.word_140 != 0
        || kind != 4
        || subkind != 6
    {
        return Ok(BungeeActivation::Unchanged);
    }
    let original = actor.position;
    let mut clearance = 0_i32;
    loop {
        let target = crate::ground_step::GroundPosition::new(
            original.x,
            original.y.wrapping_add(clearance).wrapping_add(0x60000),
        );
        if target.y >> 16 >= world.waterline() || !world.try_position(source, target)? {
            break;
        }
        clearance = clearance.wrapping_add(0x60000);
        if clearance >= 0x1a40000 {
            break;
        }
    }
    world.collision_mask(source, 0x40000)?;
    //The original ignores this restore setter's return before restoring7c.
    world.try_position(source, original)?;
    world.collision_mask(source, actor.mask_7c)?;
    if actor.word_198.wrapping_sub(6).wrapping_shl(16) > clearance {
        return Ok(BungeeActivation::Unchanged);
    }
    world.set_rest_1d4(source, clearance.wrapping_mul(7) / 8 - 0x320000)?;
    let before = world.view(source)?.position;
    let target = crate::ground_step::GroundPosition::new(before.x, before.y.wrapping_add(0xc0000));
    if !world.try_position(source, target)? {
        return Ok(BungeeActivation::Unchanged);
    }
    if !world.attach_c8(source, before)? {
        world.enter(source, 0x65)?;
        return Ok(BungeeActivation::ReturnedIdle);
    }
    world.enter(source, 0x79)?;
    world.bank_voice(source, 5)?;
    world.finish_tool_use(source)?;
    Ok(BungeeActivation::Activated)
}

///One422380 principal, following the caller's common provider/prefix. Signed
///IDIV truncates toward zero; every source-word addition/product wraps first.
pub fn visit_bungee_retained<W: BungeeStateWorld>(
    world: &mut W,
    source: usize,
) -> Result<(), W::Error> {
    let actor = world.view(source)?;
    let phase = actor.facing_1a0.wrapping_mul(actor.angle_104) & 0xffff;
    world.provider_phase(source, phase.wrapping_add(0x8200))?;
    //4223bd loads rest into EBP BEFORE the first D0 call. The spring read
    //comes AFTER it. Do not retain a whole BungeeState across either callback.
    let rest = world.rest_1d4(source)?;
    let length = world.value_d0(source)?;
    let spring = world
        .spring_1d8(source)?
        .wrapping_add(rest.wrapping_sub(length) / 300);
    world.set_spring_1d8(source, spring)?;
    world.set_spring_1d8(source, spring.clamp(-0x40000, 0x40000))?;
    let length = world.value_d0(source)?;
    let spring = world.spring_1d8(source)?;
    if !world.update_d4(source, length.wrapping_add(spring))? {
        let spring = world.spring_1d8(source)?;
        world.set_spring_1d8(source, spring.wrapping_mul(6) / -10)?;
    }
    let spring = world.spring_1d8(source)?;
    world.set_spring_1d8(source, fixed_mul(spring, 0xfeb8))?;
    let actor = world.view(source)?;
    if actor.word_13c == 0 || actor.word_140 != 0 {
        world.enter(source, 0x65)?;
    }
    Ok(())
}

///Shared mode78 principal, used by the actual Rope attachment route as well
///as its admitted movement owner. One export prevents divergent copies in60.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HangPrincipal {
    pub phase: i32,
    pub coefficient_a8: i32,
    pub leave: bool,
}

pub const fn hang_principal(
    angle: i32,
    facing: i32,
    word_13c: u32,
    word_140: u32,
) -> HangPrincipal {
    HangPrincipal {
        phase: (facing.wrapping_mul(angle).wrapping_neg() & 0xffff).wrapping_sub(0xbe00),
        coefficient_a8: 0x3ae1,
        leave: word_13c == 0 || word_140 != 0,
    }
}
