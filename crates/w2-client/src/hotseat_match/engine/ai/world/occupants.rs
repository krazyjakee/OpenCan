use super::World;
use crate::StringErr;
use crate::hotseat_match::PreparedMatchResources;
use crate::hotseat_match::engine::common_registry;
use w2_sim::terrain::{ClipRect, MonoMask};

/// One registry entry of the pixel query: a holder to test, or the error
/// the original scan raises when it reaches that entry.
enum Occupant<'a> {
    Holder {
        left: i32,
        top: i32,
        /// The holder's clip, translated to match pixels: `get` is zero
        /// outside it, so the inline test only skips calls answering zero.
        clip: Option<ClipRect>,
        mask: PixelMask<'a>,
    },
    Error(String),
}

/// A borrowed, already validated mask. Keep its addressing fields beside the
/// row bytes so the ballistic inner loop need not call the general accessor.
#[derive(Clone, Copy)]
pub(super) struct PixelMask<'a> {
    rows: &'a [u8],
    stride: usize,
    clip: ClipRect,
}

impl<'a> PixelMask<'a> {
    pub(super) fn new(mask: MonoMask<'a>) -> Self {
        Self {
            rows: mask.rows(),
            stride: mask.layout().stride(),
            clip: mask.layout().clip(),
        }
    }

    #[inline]
    pub(super) fn occupied(&self, x: i32, y: i32) -> bool {
        let clip = self.clip;
        if x < clip.left || x >= clip.right || y < clip.top || y >= clip.bottom {
            return false;
        }
        // MonoMask validated both storage and clip. These nonnegative pixel
        // coordinates therefore address an existing row and logical byte.
        self.rows[y as usize * self.stride + (x as usize >> 3)] & (1 << (x & 7)) != 0
    }
}

impl Occupant<'_> {
    fn occupied(&self, x: i32, y: i32) -> Result<bool, String> {
        match self {
            Self::Holder {
                left,
                top,
                clip,
                mask,
            } => Ok(clip.is_none_or(|clip| {
                x >= clip.left && x < clip.right && y >= clip.top && y < clip.bottom
            }) && mask.occupied(x.wrapping_sub(*left), y.wrapping_sub(*top))),
            Self::Error(error) => Err(error.clone()),
        }
    }
}

struct PixelBands {
    first: i32,
    rows: Vec<Vec<usize>>,
}

pub(super) struct Occupants<'a> {
    entries: Vec<Occupant<'a>>,
    bands: Option<PixelBands>,
}

impl<'a> Occupants<'a> {
    fn new(entries: Vec<Occupant<'a>>) -> Self {
        let mut range: Option<(i32, i32)> = None;
        for entry in &entries {
            let Occupant::Holder {
                clip: Some(clip), ..
            } = entry
            else {
                // Preserve the original first-hit/error order and wrapping
                // coordinate behavior through the complete scan.
                return Self {
                    entries,
                    bands: None,
                };
            };
            if clip.left < clip.right && clip.top < clip.bottom {
                let low = clip.top >> 5;
                let high = (clip.bottom - 1) >> 5;
                range = Some(range.map_or((low, high), |(a, b)| (a.min(low), b.max(high))));
            }
        }
        let (first, last) = range.unwrap_or((0, -1));
        let count = (last - first + 1) as usize;
        if count > 4096 {
            // This bounds only optional index storage, never actors or queries.
            return Self {
                entries,
                bands: None,
            };
        }
        let mut rows = vec![Vec::new(); count];
        for (index, entry) in entries.iter().enumerate() {
            if let Occupant::Holder {
                clip: Some(clip), ..
            } = entry
                && clip.left < clip.right
                && clip.top < clip.bottom
            {
                for band in (clip.top >> 5)..=((clip.bottom - 1) >> 5) {
                    rows[(band - first) as usize].push(index);
                }
            }
        }
        Self {
            entries,
            bands: Some(PixelBands { first, rows }),
        }
    }

    pub(super) fn occupied(&self, x: i32, y: i32) -> Result<bool, String> {
        if let Some(bands) = &self.bands {
            let band = (y >> 5) - bands.first;
            if let Some(indices) = usize::try_from(band)
                .ok()
                .and_then(|band| bands.rows.get(band))
            {
                for &index in indices {
                    if self.entries[index].occupied(x, y)? {
                        return Ok(true);
                    }
                }
            }
            return Ok(false);
        }
        self.scan(x, y)
    }

    fn scan(&self, x: i32, y: i32) -> Result<bool, String> {
        for entry in &self.entries {
            if entry.occupied(x, y)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl<'a> World<'a, '_> {
    ///The same logical holder projection used by the normal physical registry,
    ///borrowed at a pixel. The current actor is excluded from the CPU's image;
    ///no terrain or entity storage is painted or retained by this query. An
    ///entry the original scan would fail on ends the list with its error.
    pub(super) fn occupants(&self) -> Result<Occupants<'a>, String> {
        let resources: &'a PreparedMatchResources = self.resources;
        let mut occupants = Vec::new();
        let mask = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .word_7c
            & !0x40000;
        let fail = |occupants: &mut Vec<Occupant<'a>>, error: String| {
            occupants.push(Occupant::Error(error));
        };
        for entry in self.registry.physical_entries() {
            let (position, holder, enabled, class) = match entry.entity {
                common_registry::RegistryEntity::Actor { slot } => {
                    if usize::from(slot) == self.slot {
                        continue;
                    }
                    let actor = match self.services.actor(usize::from(slot)) {
                        Ok(actor) => actor,
                        Err(error) => {
                            fail(&mut occupants, error.to_string());
                            break;
                        }
                    };
                    let body = actor.words().body;
                    (
                        body.contact.landing.position,
                        &resources.worm,
                        body.word_84 != 0,
                        body.contact.landing.entry.word_78,
                    )
                }
                common_registry::RegistryEntity::Projectile { slot, order } => {
                    let Some(entry) = self.entries[usize::from(slot)]
                        .as_ref()
                        .filter(|entry| entry.order == order)
                    else {
                        fail(
                            &mut occupants,
                            "CPU pixel query lost a projectile identity.".into(),
                        );
                        break;
                    };
                    let class = entry
                        .world
                        .map(|world| u32::from(world.category()))
                        .unwrap_or(if entry.mine.is_some() { 13 } else { 20 });
                    let Some(bit) = 1_u32.checked_shl(class) else {
                        fail(&mut occupants, "CPU registry class is invalid.".into());
                        break;
                    };
                    if mask & bit == 0 {
                        continue;
                    }
                    let selector = if let Some(world) = entry.world {
                        world.footprint_selector()
                    } else if entry.strike_payload {
                        match self.configuration.weapons[entry.weapon].strike {
                            Some(strike) => strike.payload.visual().footprint_selector,
                            None => {
                                fail(
                                    &mut occupants,
                                    "CPU strike holder has no checked profile.".into(),
                                );
                                break;
                            }
                        }
                    } else {
                        3
                    };
                    if entry.flame.is_some()
                        || entry.fire_spark.is_some()
                        || entry.dragon_ball.is_some()
                        || entry.strike_carrier.is_some()
                    {
                        fail(
                            &mut occupants,
                            "CPU pixel query requires the selected specialized physical holder."
                                .into(),
                        );
                        break;
                    }
                    let holder = match resources.projectile_footprint(selector) {
                        Ok(holder) => holder,
                        Err(error) => {
                            fail(&mut occupants, error);
                            break;
                        }
                    };
                    (
                        entry.body.position,
                        holder,
                        entry.body.enabled && !entry.body.removed,
                        class,
                    )
                }
                common_registry::RegistryEntity::Grave { .. } => {
                    if mask & (1 << 15) != 0 {
                        fail(
                            &mut occupants,
                            "CPU pixel query requires the selected grave holder.".into(),
                        );
                        break;
                    }
                    continue;
                }
            };
            if !enabled {
                continue;
            }
            let Some(bit) = 1_u32.checked_shl(class) else {
                fail(&mut occupants, "CPU pixel class is invalid.".into());
                break;
            };
            if mask & bit == 0 {
                continue;
            }
            let left = (position.x >> 16).wrapping_add(holder.offset.0);
            let top = (position.y >> 16).wrapping_add(holder.offset.1);
            let mask = holder.mask();
            let local = mask.layout().clip();
            //A translated clip that would wrap keeps the plain get instead.
            let clip = match (
                local.left.checked_add(left),
                local.right.checked_add(left),
                local.top.checked_add(top),
                local.bottom.checked_add(top),
            ) {
                (Some(left), Some(right), Some(top), Some(bottom)) => Some(ClipRect {
                    left,
                    top,
                    right,
                    bottom,
                }),
                _ => None,
            };
            occupants.push(Occupant::Holder {
                left,
                top,
                clip,
                mask: PixelMask::new(mask),
            });
        }
        Ok(Occupants::new(occupants))
    }
}
