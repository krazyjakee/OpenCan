use super::{DigActorView, TerrainToolWorld};

///Minimal shared mode-exit capability. An incoming receiver borrows the same
///actor/registry/providers without having to construct a firing action context.
pub trait TorchExitWorld {
    type Error;
    fn view(&self, source: u32) -> Result<DigActorView, Self::Error>;
    fn body_90(&mut self, source: u32, value: u32) -> Result<(), Self::Error>;
    fn position_f8(&mut self, source: u32, target: [i32; 2]) -> Result<bool, Self::Error>;
    fn try_position(&mut self, source: u32, target: [i32; 2]) -> Result<bool, Self::Error>;
    fn clear_provider(&mut self, source: u32) -> Result<(), Self::Error>;
    fn selected_aim_resource(&self, source: u32) -> Result<u32, Self::Error>;
    fn append_provider_at(
        &mut self,
        source: u32,
        resource: u32,
        phase: i32,
    ) -> Result<(), Self::Error>;
    fn entry_18c(&mut self, source: u32, value: u32) -> Result<(), Self::Error>;
}
impl<W: TerrainToolWorld> TorchExitWorld for W {
    type Error = W::Error;
    fn view(&self, source: u32) -> Result<DigActorView, Self::Error> {
        TerrainToolWorld::view(self, source)
    }
    fn body_90(&mut self, source: u32, value: u32) -> Result<(), Self::Error> {
        TerrainToolWorld::body_90(self, source, value)
    }
    fn position_f8(&mut self, source: u32, target: [i32; 2]) -> Result<bool, Self::Error> {
        TerrainToolWorld::position_f8(self, source, target)
    }
    fn try_position(&mut self, source: u32, target: [i32; 2]) -> Result<bool, Self::Error> {
        TerrainToolWorld::try_position(self, source, target)
    }
    fn clear_provider(&mut self, source: u32) -> Result<(), Self::Error> {
        TerrainToolWorld::clear_provider(self, source)
    }
    fn selected_aim_resource(&self, source: u32) -> Result<u32, Self::Error> {
        TerrainToolWorld::selected_aim_resource(self, source)
    }
    fn append_provider_at(
        &mut self,
        source: u32,
        resource: u32,
        phase: i32,
    ) -> Result<(), Self::Error> {
        TerrainToolWorld::append_provider_at(self, source, resource, phase)
    }
    fn entry_18c(&mut self, source: u32, value: u32) -> Result<(), Self::Error> {
        TerrainToolWorld::entry_18c(self, source, value)
    }
}

///Complete422a20, called synchronously by4194f0 whenever OLD mode is71,
///including a real71->71 entry. The common owner must call it BEFORE changing
///the mode or its entry flags; an already committed hit/fall/death mode is too
///late. This performs no extra tick, physics controller, RNG draw or terrain
///write, and does not invent a loop-audio teardown.
pub fn exit_torch<W: TorchExitWorld>(world: &mut W, source: u32) -> Result<(), W::Error> {
    world.body_90(source, 0)?;
    let position = world.view(source)?.position;
    if !world.position_f8(source, [position[0], position[1].wrapping_add(6 << 16)])? {
        return Ok(());
    }
    let mut y = position[1];
    if world.try_position(source, [position[0], y.wrapping_add(1 << 16)])? {
        loop {
            y = y.wrapping_add(1 << 16);
            if !world.try_position(source, [position[0], y.wrapping_add(1 << 16)])? {
                break;
            }
        }
    }
    //The provider is restored even when the FIRST one-pixel commit fails.
    //Only the six-pixelf8 rejection skips this entire branch. Preserve the
    //actual clear -> selected-resource lookup -> append(current220) order.
    world.clear_provider(source)?;
    let aim = world.view(source)?.aim;
    let resource = world.selected_aim_resource(source)?;
    world.append_provider_at(source, resource, aim)?;
    world.entry_18c(source, 1)
}
