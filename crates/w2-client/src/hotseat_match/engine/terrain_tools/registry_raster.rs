//! Exact44fc90 scratch projection for4127f0. This borrows the current physical
//! registry; it never steps, changes or retains a second body/terrain owner.
use super::NormalTerrainToolContext;
use crate::StringErr;
use crate::hotseat_match::{MatchFootprint, PreparedMatchResources};
use w2_sim::terrain::MonoMaskMut;

const GIRDER_CATEGORIES: u32 = 0xfffbffff;

pub(super) fn scratch(ctx: &NormalTerrainToolContext<'_, '_>) -> Result<Vec<u8>, String> {
    let stage = ctx.changes.stage(ctx.resources)?;
    //4127f0 first copies the whole 1920x696 collision plane into scratch
    //with43eef0 flags0: dispatcher43ef30 mode0, opaque row copy4018c2. The
    //full-size same-layout copy needs no clipping, so it is this clone.
    let mut rows = stage.collision;
    let mut destination =
        MonoMaskMut::new(ctx.resources.terrain.mask().layout(), &mut rows).string_err()?;
    //The supplied exclusion POINTER is null, not physical slot0. Every
    //allocated worm participates when its actual84 enable word is nonzero;
    //health, motion, virtualF0 and the querying actor's identity do not filter.
    for actor in ctx.services.actors().iter().flatten() {
        let body = actor.words().body;
        raster(
            &mut destination,
            body.contact.landing.entry.word_78,
            body.word_84 != 0,
            [
                body.contact.landing.position.x,
                body.contact.landing.position.y,
            ],
            &ctx.resources.worm,
        );
    }
    for entry in ctx.projectiles.iter().flatten() {
        //These45bc00 children never run4138d0/413c40 physical insertion.
        //Their compatibility BallisticBody is not an original registry body.
        if entry.dragon_ball.is_some()
            || entry.flame.is_some()
            || entry.fire_spark.is_some()
            || entry.strike_carrier.is_some()
            || entry.body.removed
            || !entry.body.enabled
        {
            continue;
        }
        let footprint = projectile_holder(ctx.resources, ctx.configuration, entry)?;
        raster(
            &mut destination,
            entry
                .world
                .map(|world| u32::from(world.category()))
                .unwrap_or(if entry.mine.is_some() { 13 } else { 20 }),
            true,
            [entry.body.position.x, entry.body.position.y],
            footprint,
        );
    }
    for grave in ctx.graves.iter().flatten() {
        if grave.body.removed {
            continue;
        }
        //Cached42bda0 ->4138d0(categoryf,selector3) uses the same7x5
        //world208 holder; wet/active/damage are not raster filters.
        raster(
            &mut destination,
            15,
            grave.body.enabled,
            [grave.body.position.x, grave.body.position.y],
            &ctx.resources.projectile,
        );
    }
    Ok(rows)
}

fn projectile_holder<'a>(
    resources: &'a PreparedMatchResources,
    configuration: &crate::hotseat_match::CheckedHotseatSetup,
    entry: &crate::hotseat_match::MatchProjectile,
) -> Result<&'a MatchFootprint, String> {
    let selector = if let Some(world) = entry.world {
        world.footprint_selector()
    } else if entry.strike_payload {
        configuration
            .weapons
            .get(entry.weapon)
            .and_then(|weapon| weapon.strike)
            .ok_or("Girder admission requires the checked strike holder profile.")?
            .payload
            .visual()
            .footprint_selector
    } else if let Some(profile) = configuration
        .weapons
        .get(entry.weapon)
        .and_then(|weapon| weapon.animal)
    {
        profile.footprint_selector
    } else {
        3
    };
    resources.projectile_footprint(selector)
}

///The original uses holder128's width/height and primary18, with integer
///bodyCC/D0 minus holder10/14. MatchFootprint.offset already equals negative
///holder origin. The Girder caller supplies zero translation and no exclusion.
pub(super) fn raster(
    destination: &mut MonoMaskMut<'_>,
    category: u32,
    enabled: bool,
    position: [i32; 2],
    holder: &MatchFootprint,
) {
    if !enabled || category >= 32 || GIRDER_CATEGORIES & (1u32 << category) == 0 {
        return;
    }
    let source = holder.mask();
    let layout = source.layout();
    let left = (position[0] >> 16).wrapping_add(holder.offset.0);
    let top = (position[1] >> 16).wrapping_add(holder.offset.1);
    for y in 0..i32::from(layout.height()) {
        for x in 0..i32::from(layout.width()) {
            if source.get(x, y) != 0 {
                destination.set(left.wrapping_add(x), top.wrapping_add(y), 1);
            }
        }
    }
}
