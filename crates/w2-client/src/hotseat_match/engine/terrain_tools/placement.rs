use super::NormalTerrainToolContext;
use crate::StringErr;
use w2_sim::terrain_tools::{GirderAdmissionWorld, GirderPlacement, GirderVariant, admit_girder};

///Only the owned4127f0 validator creates this token. The ordinary common input
///owner cannot enable a terrain write merely by supplying a cursor rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct AdmittedGirderPlacement {
    placement: GirderPlacement,
}

impl AdmittedGirderPlacement {
    pub(in crate::hotseat_match::engine) const fn placement(self) -> GirderPlacement {
        self.placement
    }
}

pub(super) fn admit_current(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
) -> Result<Option<AdmittedGirderPlacement>, String> {
    let Some(target) = ctx.controls.targets[slot] else {
        return Ok(None);
    };
    let variant = GirderVariant::checked(ctx.controls.girder_variant[slot], 18)
        .ok_or("The selected Girder source image is unavailable.")?;
    let size = ctx.resources.girder_image(variant)?.size();
    let point = target.point();
    let placement = GirderPlacement::from_target(variant, [point.x, point.y], size)
        .ok_or("The selected Girder source dimensions are invalid.")?;
    let restrict = ctx.configuration.girder_restrict_word;
    if admit_girder(&mut Admission { ctx, slot }, placement, restrict)? {
        Ok(Some(AdmittedGirderPlacement { placement }))
    } else {
        Ok(None)
    }
}

struct Admission<'a, 'session, 'owner> {
    ctx: &'a mut NormalTerrainToolContext<'owner, 'session>,
    slot: usize,
}
impl GirderAdmissionWorld for Admission<'_, '_, '_> {
    type Error = String;
    fn actor_position(&mut self) -> Result<Option<[i32; 2]>, String> {
        Ok(self
            .ctx
            .services
            .actors()
            .get(self.slot)
            .and_then(Option::as_ref)
            .map(|actor| {
                let position = actor.words().body.contact.landing.position;
                [position.x, position.y]
            }))
    }
    fn overlaps(&mut self, placement: GirderPlacement) -> Result<bool, String> {
        let rows = registry_scratch(self.ctx)?;
        let scratch =
            w2_sim::terrain::MonoMask::new(self.ctx.resources.terrain.mask().layout(), &rows)
                .string_err()?;
        super::girder_pixels::overlaps(
            self.ctx.resources.girder_image(placement.variant)?,
            scratch,
            placement.pixel,
        )
    }
}

fn registry_scratch(ctx: &NormalTerrainToolContext<'_, '_>) -> Result<Vec<u8>, String> {
    super::registry_raster::scratch(ctx)
}
