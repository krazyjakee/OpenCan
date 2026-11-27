//! Normal match terrain-tool behavior. Family algorithms and the borrowed
//! actor/control adapter live here; common owners provide only shared services.

mod bindings;
mod control;
mod girder;
mod girder_pixels;
mod host;
mod mode_exit;
mod normal_world;
mod placement;
mod profile;
mod registry_raster;
mod resources;
pub(super) use girder_pixels::{apply_plane as apply_girder_plane, overlaps as girder_overlaps};
pub(super) use mode_exit::{ExitRegistry, before_entry};
pub(super) use registry_raster::scratch_from as girder_scratch;

pub(super) use bindings::{GirderPlane, ToolRosterOperation};
pub(super) use control::{aim_tool, begin_tool, normal_actor_control};
pub(super) use girder::apply_girder;
pub(in crate::hotseat_match) use profile::{PreparedTerrainTool, profile};
pub(in crate::hotseat_match) use resources::{
    PreparedGirderBank, PreparedGirderImage, PreparedToolMasks,
};

pub(in crate::hotseat_match) fn sprite_bindings(
    id: w2_sim::terrain_tools::TerrainToolId,
) -> &'static [(u32, &'static str)] {
    use w2_sim::terrain_tools::TerrainToolId;
    let bindings = crate::hotseat_match::resources::TERRAIN_TOOL_SPRITES;
    match id {
        TerrainToolId::BlowTorch => &bindings[..3],
        TerrainToolId::PneumaticDrill => &bindings[3..6],
        TerrainToolId::Girder => &bindings[6..],
    }
}
