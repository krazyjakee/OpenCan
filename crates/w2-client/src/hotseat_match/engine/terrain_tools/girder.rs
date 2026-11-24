use super::super::melee_host::NormalMeleeContext;
use super::{GirderPlane, ToolRosterOperation, host};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::terrain_tools::{GirderPlacement, GirderWorld, place_girder};

impl NormalMeleeContext<'_, '_> {
    pub(in crate::hotseat_match::engine) fn tool_identity(
        &self,
        source: u32,
    ) -> Result<[u32; 2], String> {
        let slot =
            usize::try_from(source).map_err(|_| "The terrain-tool source is unavailable.")?;
        let actor = self.services.actor(slot).string_err()?;
        let entry = actor.words().body.contact.landing.entry;
        Ok([entry.word_134, entry.word_138])
    }
}
impl GirderWorld for NormalMeleeContext<'_, '_> {
    type Error = String;
    fn add_holder_plane(&mut self, placement: GirderPlacement) -> Result<(), String> {
        host::girder_plane(self, GirderPlane::Holder, placement)
    }
    fn add_primary_plane(&mut self, placement: GirderPlacement) -> Result<(), String> {
        host::girder_plane(self, GirderPlane::Primary, placement)
    }
    fn invalidate(&mut self, bounds: [i32; 4]) -> Result<(), String> {
        host::invalidate(self, bounds)
    }
    fn sound(&mut self, source: u32, cue: u32, kind: u32) -> Result<(), String> {
        NormalMeleeContext::sound(self, source, cue, kind)
    }
    fn mark_team(&mut self, source: u32, marker: u32) -> Result<(), String> {
        let identity = self.tool_identity(source)?;
        host::roster(self, identity, ToolRosterOperation::Mark416080, marker)
    }
    fn acknowledge_team(&mut self, source: u32, marker: u32) -> Result<(), String> {
        let identity = self.tool_identity(source)?;
        host::roster(
            self,
            identity,
            ToolRosterOperation::Acknowledge4160c0,
            marker,
        )
    }
}
///Immediate424f20, after OWNED placement admission in the same transaction.
pub(in crate::hotseat_match::engine) fn apply_girder(
    ctx: &mut NormalMeleeContext<'_, '_>,
    slot: usize,
    placement: GirderPlacement,
) -> Result<(), String> {
    if slot >= MATCH_WORMS {
        return Err("A Girder operation requires a physical actor slot.".to_owned());
    }
    ctx.services.actor(slot).string_err()?;
    place_girder(ctx, slot as u32, placement)
}
