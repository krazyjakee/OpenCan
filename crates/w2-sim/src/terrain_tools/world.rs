use super::{DigMask, DigProfile, DigState, TerrainToolProfile, drill_cuts, drill_sample};
use crate::melee::{MeleeContacts, visit_contacts};

///Transient observation of the SAME physical actor, not retained actor storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DigActorView {
    pub position: [i32; 2],
    pub facing: i32,
    pub aim: i32,
    pub provider_resource: u32,
    pub collision_mask: u32,
}

///Shared synchronous primitives lent by the normal MatchCore transaction.
///No implementation may queue contacts or replace fc with a direct pose write.
pub trait TerrainToolWorld: MeleeContacts {
    fn view(&self, source: u32) -> Result<DigActorView, Self::Error>;
    fn actor_update(&mut self, source: u32) -> Result<(), Self::Error>;
    ///Common4194f0 entry, including the OWNED exit_torch callback whenever
    ///the actual OLD mode is71, before flags/mode change. Owned new entry and
    ///principal operations are below; a late cleanup is not equivalent.
    fn enter_mode(&mut self, source: u32, mode: u32) -> Result<(), Self::Error>;
    fn provider(&mut self, source: u32, resource: u32, clear: bool) -> Result<(), Self::Error>;
    fn provider_phase(&mut self, source: u32, phase: i32) -> Result<(), Self::Error>;
    fn clear_provider(&mut self, source: u32) -> Result<(), Self::Error>;
    ///4238f0 on the CURRENT checked selected descriptor, not a hardcoded70.
    fn selected_aim_resource(&self, source: u32) -> Result<u32, Self::Error>;
    fn append_provider_at(
        &mut self,
        source: u32,
        resource: u32,
        phase: i32,
    ) -> Result<(), Self::Error>;
    fn clear_aim_tracking(&mut self, source: u32) -> Result<(), Self::Error>;
    fn body_90(&mut self, source: u32, value: u32) -> Result<(), Self::Error>;
    fn mark_team(&mut self, source: u32, marker: u32) -> Result<(), Self::Error>;
    fn acknowledge_team(&mut self, source: u32, marker: u32) -> Result<(), Self::Error>;
    fn draw_1138(&mut self) -> Result<u32, Self::Error>;
    fn erase(&mut self, mask: DigMask, pixel: [i32; 2]) -> Result<(), Self::Error>;
    ///40a940: on acceptance commitCC/D0 and clearF4, otherwise retain them.
    fn try_position(&mut self, source: u32, target: [i32; 2]) -> Result<bool, Self::Error>;
    ///Original virtualf8 result without committing a position. This is not
    ///the44ff30 collision predicate and must not be replaced by its inverse.
    fn position_f8(&mut self, source: u32, target: [i32; 2]) -> Result<bool, Self::Error>;
    fn entry_18c(&mut self, source: u32, value: u32) -> Result<(), Self::Error>;
    ///44ff30 collision polarity, separate from the position setter above.
    fn registry_collision(&mut self, source: u32, target: [i32; 2]) -> Result<bool, Self::Error>;
    fn collision_mask(&mut self, source: u32, mask: u32) -> Result<(), Self::Error>;
    fn loop_active(&self, source: u32) -> Result<bool, Self::Error>;
    ///Exact41d050 arguments; the common audio owner retains314 and resolves
    ///source identity. A native handle never becomes a simulation identity.
    fn start_loop(&mut self, source: u32, words: [u32; 4]) -> Result<(), Self::Error>;
    fn loop_volume(&mut self, source: u32, volume: i32) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigVisit {
    Continuing,
    Stopped,
}

///Called by the actual kind4 factory at the existing actor's mode transition.
pub fn enter_digging<W: TerrainToolWorld>(
    world: &mut W,
    source: u32,
    profile: TerrainToolProfile,
    state: &mut DigState,
) -> Result<(), W::Error> {
    match profile {
        TerrainToolProfile::PneumaticDrill(dig) => {
            world.enter_mode(source, 0x6e)?;
            world.acknowledge_team(source, 3)?;
            world.provider(source, 0x93, true)?;
            *state = DigState::new(dig.duration_ms);
        }
        TerrainToolProfile::BlowTorch(dig) => {
            world.enter_mode(source, 0x71)?;
            world.mark_team(source, 3)?;
            world.acknowledge_team(source, 5)?;
            let actor = world.view(source)?;
            let requested = actor.position.map(|word| word & !0xffff);
            world.try_position(source, requested)?;
            state.enter_torch(dig.duration_ms, requested[0]);
            world.provider(source, 0x73, true)?;
            world.clear_aim_tracking(source)?;
            world.body_90(source, 1)?;
        }
        TerrainToolProfile::Girder => {}
    }
    Ok(())
}

///One original principal, never another actor prefix, physics step or clock.
pub fn visit_digging<W: TerrainToolWorld>(
    world: &mut W,
    source: u32,
    profile: TerrainToolProfile,
    state: &mut DigState,
) -> Result<DigVisit, W::Error> {
    match profile {
        TerrainToolProfile::PneumaticDrill(dig) => drill(world, source, dig, state),
        TerrainToolProfile::BlowTorch(dig) => torch(world, source, dig, state),
        TerrainToolProfile::Girder => Ok(DigVisit::Continuing),
    }
}

fn drill<W: TerrainToolWorld>(
    world: &mut W,
    source: u32,
    profile: DigProfile,
    state: &mut DigState,
) -> Result<DigVisit, W::Error> {
    if !world.loop_active(source)? {
        world.start_loop(source, [0x10034, 0x10000, 0, 0])?;
    }
    world.actor_update(source)?;
    let actor = world.view(source)?;
    let mut sample = actor.position;
    let continuing = state.decrement();
    if drill_cuts(world.draw_1138()?) {
        let x = world.draw_1138()?;
        let y = world.draw_1138()?;
        sample = drill_sample(sample, actor.facing, x, y).expect("checked normal facing");
        world.erase(DigMask::Drill, sample.map(|word| word >> 16))?;
        //The sign draw occurs AFTER the terrain write, before immediate426.
        let spec = profile
            .drill_contact(sample, world.draw_1138()?)
            .expect("checked unsigned GAME contact profile");
        visit_contacts(world, source, spec)?;
    }
    if world.loop_active(source)? {
        let contact =
            world.registry_collision(source, [sample[0], sample[1].wrapping_add(8 << 16)])?;
        world.loop_volume(source, if contact { 65536 } else { 0 })?;
    }
    if !continuing {
        world.enter_mode(source, 0x65)?;
        return Ok(DigVisit::Stopped);
    }
    Ok(DigVisit::Continuing)
}

fn torch<W: TerrainToolWorld>(
    world: &mut W,
    source: u32,
    profile: DigProfile,
    state: &mut DigState,
) -> Result<DigVisit, W::Error> {
    let actor = world.view(source)?;
    if actor.provider_resource != 0x73 {
        return Ok(DigVisit::Continuing);
    }
    let direction = TerrainToolProfile::BlowTorch(profile)
        .packet_direction(actor.aim, actor.facing)
        .expect("checked normal aim and facing");
    let proposed = state
        .torch_position(actor.position, actor.facing, direction[1])
        .expect("checked normal facing");
    world.provider_phase(source, state.torch_phase)?;
    visit_contacts(
        world,
        source,
        profile
            .torch_contact(proposed, actor.facing)
            .expect("checked unsigned GAME contact profile"),
    )?;
    let mask = DigMask::torch(world.view(source)?.facing, direction[1])
        .expect("checked authoritative facing after contact");
    world.erase(mask, proposed.map(|word| word >> 16))?;
    let saved = world.view(source)?.collision_mask;
    world.collision_mask(source, 0x40000)?;
    let accepted = world.try_position(source, proposed)?;
    world.collision_mask(source, saved)?;
    if !accepted {
        world.enter_mode(source, 0x65)?;
        return Ok(DigVisit::Stopped);
    }
    if world.try_position(source, [proposed[0], proposed[1].wrapping_add(6 << 16)])? {
        world.try_position(source, actor.position)?;
        world.enter_mode(source, 0x65)?;
        return Ok(DigVisit::Stopped);
    }
    if !state.decrement() {
        world.enter_mode(source, 0x65)?;
        return Ok(DigVisit::Stopped);
    }
    world.actor_update(source)?;
    Ok(DigVisit::Continuing)
}
