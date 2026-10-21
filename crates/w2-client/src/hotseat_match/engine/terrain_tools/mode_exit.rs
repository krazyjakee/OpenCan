//! Synchronous old71 cleanup borrowed at incoming common mode transitions.
use super::super::constraint_host;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use crate::hotseat_match::{CheckedHotseatSetup, MatchControls, PreparedMatchResources};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    ground_step::GroundPosition,
    terrain_tools::{DigActorView, TorchExitWorld},
    worm_movement::MovementMatchServices,
};

#[derive(Clone, Copy)]
pub(in crate::hotseat_match::engine) struct ExitRegistry<'a> {
    pub configuration: &'a CheckedHotseatSetup,
    pub projectiles: &'a ProjectilePool,
    pub graves: &'a [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
}

///Run before4194f0's flags/provider/mode tail, after any earlier operations
///already performed by the actual caller. No later control visit replays it.
pub(in crate::hotseat_match::engine) fn before_entry(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    controls: &mut MatchControls,
    resources: &PreparedMatchResources,
    collision: &[u8],
    registry: Option<ExitRegistry<'_>>,
    slot: usize,
) -> Result<(), String> {
    let mode = services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_8c;
    if mode != 0x71 {
        return Ok(());
    }
    let registry = registry.ok_or("The Torch exit requires its current physical registry.")?;
    w2_sim::terrain_tools::exit_torch(
        &mut ExitWorld {
            services,
            controls,
            resources,
            collision,
            registry,
        },
        slot as u32,
    )
}

struct ExitWorld<'a, 'session> {
    services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    controls: &'a mut MatchControls,
    resources: &'a PreparedMatchResources,
    collision: &'a [u8],
    registry: ExitRegistry<'a>,
}
fn slot(source: u32) -> Result<usize, String> {
    if source < MATCH_WORMS as u32 {
        Ok(source as usize)
    } else {
        Err("The exit has no physical worm identity.".to_owned())
    }
}
impl TorchExitWorld for ExitWorld<'_, '_> {
    type Error = String;
    fn view(&self, source: u32) -> Result<DigActorView, String> {
        let slot = slot(source)?;
        let words = self.services.actor(slot).string_err()?.words();
        Ok(DigActorView {
            position: [
                words.body.contact.landing.position.x,
                words.body.contact.landing.position.y,
            ],
            facing: words.body.contact.word_1a0 as i32,
            aim: self.controls.shooting[slot].aim,
            provider_resource: words.provider.current.resource_8,
            collision_mask: words.body.word_7c,
        })
    }
    fn body_90(&mut self, source: u32, value: u32) -> Result<(), String> {
        self.services
            .set_dig_body90(slot(source)?, value)
            .string_err()
    }
    fn position_f8(&mut self, source: u32, target: [i32; 2]) -> Result<bool, String> {
        constraint_host::position_blocked(
            self.services,
            self.resources,
            self.registry.configuration,
            self.registry.projectiles,
            self.registry.graves,
            self.collision,
            slot(source)?,
            GroundPosition::new(target[0], target[1]),
        )
    }
    fn try_position(&mut self, source: u32, target: [i32; 2]) -> Result<bool, String> {
        let slot = slot(source)?;
        let target = GroundPosition::new(target[0], target[1]);
        if constraint_host::position_blocked(
            self.services,
            self.resources,
            self.registry.configuration,
            self.registry.projectiles,
            self.registry.graves,
            self.collision,
            slot,
            target,
        )? {
            return Ok(false);
        }
        self.services
            .commit_registry_position(slot, target)
            .string_err()?;
        Ok(true)
    }
    fn clear_provider(&mut self, source: u32) -> Result<(), String> {
        self.services
            .set_match_provider(slot(source)?, true, &[])
            .string_err()
    }
    fn selected_aim_resource(&self, source: u32) -> Result<u32, String> {
        let selected = self.controls.selected_weapons[slot(source)?];
        let weapon = self
            .registry
            .configuration
            .weapons
            .get(selected)
            .ok_or("The current exit descriptor is unavailable.")?;
        let tool = weapon
            .terrain_tool
            .ok_or("The selected exit descriptor has no prepared aiming resource.")?;
        Ok(tool.behavior.id().aim_resource())
    }
    fn append_provider_at(&mut self, source: u32, resource: u32, phase: i32) -> Result<(), String> {
        let pose = self.resources.pose(resource, phase as u32)?;
        self.services
            .set_match_provider(slot(source)?, false, &[pose])
            .string_err()
    }
    fn entry_18c(&mut self, source: u32, value: u32) -> Result<(), String> {
        self.services
            .set_dig_entry18c(slot(source)?, value)
            .string_err()
    }
}
