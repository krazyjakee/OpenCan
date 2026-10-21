///Selected resource-table identity. The normal resource owner supplies the
///actual table extent; no modulo alias or invented rotation count is accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GirderVariant(u32);

impl GirderVariant {
    pub fn checked(raw: i32, resource_count: usize) -> Option<Self> {
        let index = usize::try_from(raw).ok()?;
        (index < resource_count).then_some(Self(raw as u32))
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    ///424f20 reconstructs the selected index from signed quotient/remainder9.
    ///It does not rotate a bitmap or wrap an invalid selection into the bank.
    pub const fn bank_cell(self) -> [u32; 2] {
        [self.0 / 9, self.0 % 9]
    }
}

///`0x412740`, called by team event 412 (`0x4084cd`) when the newly selected
///physical weapon is Girder: shift the retained signed16.16 cursor by whole
///pixels so the centred image (truncating halves) starts at or after zero and
///ends at or before literal1920x696. Each axis's right/bottom test reuses the
///ORIGINAL left/top edge, so an image wider than the world is moved twice.
pub fn clamp_girder_cursor(cursor: [i32; 2], size: [i32; 2]) -> [i32; 2] {
    let mut clamped = cursor;
    for (axis, limit) in [1920_i32, 696].into_iter().enumerate() {
        let edge = (cursor[axis] >> 16).wrapping_sub(size[axis] / 2);
        if edge < 0 {
            clamped[axis] = clamped[axis].wrapping_sub(edge.wrapping_shl(16));
        }
        if size[axis].wrapping_add(edge) > limit {
            clamped[axis] = clamped[axis].wrapping_add(
                limit
                    .wrapping_sub(size[axis])
                    .wrapping_sub(edge)
                    .wrapping_shl(16),
            );
        }
    }
    clamped
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GirderPlacement {
    pub variant: GirderVariant,
    pub pixel: [i32; 2],
    pub size: [i32; 2],
}

impl GirderPlacement {
    ///Actor2b0/2b4 signed16.16 -> pixels, then signed size/2 truncates toward
    ///zero. Bounds are half-open, matching the invalidation arguments.
    pub fn from_target(variant: GirderVariant, target: [i32; 2], size: [i32; 2]) -> Option<Self> {
        if size.into_iter().any(|value| value <= 0) {
            return None;
        }
        Some(Self {
            variant,
            pixel: [
                (target[0] >> 16).wrapping_sub(size[0] / 2),
                (target[1] >> 16).wrapping_sub(size[1] / 2),
            ],
            size,
        })
    }

    pub fn dirty_bounds(self) -> [i32; 4] {
        [
            self.pixel[0],
            self.pixel[1],
            self.pixel[0].wrapping_add(self.size[0]),
            self.pixel[1].wrapping_add(self.size[1]),
        ]
    }

    ///4127f0 checks the complete centered image against literal1920x696
    ///before looking up the worm. Equality at right/bottom is allowed.
    pub fn inside_original_world(self) -> bool {
        self.pixel[0] >= 0
            && self.pixel[1] >= 0
            && self.pixel[0].wrapping_add(self.size[0]) <= 1920
            && self.pixel[1].wrapping_add(self.size[1]) <= 696
    }

    ///The reach measurement uses TOP LEFT, not cursor center or Euclidean
    ///distance. Actor fixed coordinates arithmetic-shift to whole pixels.
    pub fn reach_distance(self, actor: [i32; 2]) -> i32 {
        let x = self.pixel[0].wrapping_sub(actor[0] >> 16).wrapping_abs();
        let y = self.pixel[1].wrapping_sub(actor[1] >> 16).wrapping_abs();
        x.wrapping_add(y)
    }
}

///4127f0 borrows the real lookup position, then the exact scratch overlap.
///No category exclusions, collision masks or actor health are inferred here.
pub trait GirderAdmissionWorld {
    type Error;
    fn actor_position(&mut self) -> Result<Option<[i32; 2]>, Self::Error>;
    fn overlaps(&mut self, placement: GirderPlacement) -> Result<bool, Self::Error>;
}

pub fn admit_girder<W: GirderAdmissionWorld>(
    world: &mut W,
    placement: GirderPlacement,
    restrict: u16,
) -> Result<bool, W::Error> {
    if !placement.inside_original_world() {
        return Ok(false);
    }
    let Some(actor) = world.actor_position()? else {
        return Ok(false);
    };
    if placement.reach_distance(actor) > i32::from(restrict) {
        return Ok(false);
    }
    Ok(!world.overlaps(placement)?)
}

///Immediate424f20 operations on the caller's staged three-plane surface.
///The two recovered virtual3c destinations remain distinct; a visual sprite
///or an RGBA alpha footprint must not substitute for either source bitmap.
pub trait GirderWorld {
    type Error;
    fn add_holder_plane(&mut self, placement: GirderPlacement) -> Result<(), Self::Error>;
    fn add_primary_plane(&mut self, placement: GirderPlacement) -> Result<(), Self::Error>;
    fn invalidate(&mut self, bounds: [i32; 4]) -> Result<(), Self::Error>;
    fn sound(&mut self, source: u32, cue: u32, kind: u32) -> Result<(), Self::Error>;
    fn mark_team(&mut self, source: u32, marker: u32) -> Result<(), Self::Error>;
    fn acknowledge_team(&mut self, source: u32, marker: u32) -> Result<(), Self::Error>;
}

///Called only after the normal placement owner has accepted overlap/reach/
///cavern constraints. No debit or terrain mutation precedes that admission.
///The enclosing MatchCore transaction provides rollback on any failed stage.
pub fn place_girder<W: GirderWorld>(
    world: &mut W,
    source: u32,
    placement: GirderPlacement,
) -> Result<(), W::Error> {
    world.add_holder_plane(placement)?;
    world.add_primary_plane(placement)?;
    world.invalidate(placement.dirty_bounds())?;
    world.sound(source, 0x4e, 3)?;
    world.mark_team(source, 3)?;
    world.acknowledge_team(source, 10)
}
