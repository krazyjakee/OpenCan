//! Logical surface operations at the original graphics boundary. Rectangle
//! ends are exclusive; UI scaling is applied only after these integer clips.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PixelRect(pub(super) [i32; 4]);

impl PixelRect {
    pub(super) fn intersect(self, other: Self) -> Option<Self> {
        let [left, top, right, bottom] = self.0;
        let [other_left, other_top, other_right, other_bottom] = other.0;
        if right <= other_left || bottom <= other_top || left >= other_right || top >= other_bottom
        {
            return None;
        }
        let result = Self([
            left.max(other_left),
            top.max(other_top),
            right.min(other_right),
            bottom.min(other_bottom),
        ]);
        (result.0[0] < result.0[2] && result.0[1] < result.0[3]).then_some(result)
    }

    ///40d210 adds the surface's two origin words before intersecting its
    ///retained clip. Color-fill does not include the right/bottom pixels.
    pub(super) fn fill(self, offset: [i32; 2], clip: Self) -> Option<Self> {
        let [left, top, right, bottom] = self.0;
        Self([
            left.wrapping_add(offset[0]),
            top.wrapping_add(offset[1]),
            right.wrapping_add(offset[0]),
            bottom.wrapping_add(offset[1]),
        ])
        .intersect(clip)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BitmapCopy {
    pub(super) destination: PixelRect,
    pub(super) source: PixelRect,
    pub(super) source_color_key: bool,
}

///40c770's eight arguments are x,y,width,height,image,sourceX,sourceY,flags.
///The image is supplied by the checked cache. Source coordinates move by
///exactly the amount removed from the destination's left/top edges. The OS
///call receives flags|WAIT(0x10); bit0 is DDBLTFAST_SRCCOLORKEY, not alpha.
pub(super) fn bitmap_copy(
    position: [i32; 2],
    size: [i32; 2],
    source: [i32; 2],
    source_color_key: bool,
    clip: PixelRect,
) -> Option<BitmapCopy> {
    let requested = PixelRect([
        position[0],
        position[1],
        position[0].wrapping_add(size[0]),
        position[1].wrapping_add(size[1]),
    ]);
    let destination = requested.intersect(clip)?;
    let [left, top, right, bottom] = destination.0;
    let source_x = source[0].wrapping_add(left.wrapping_sub(position[0]));
    let source_y = source[1].wrapping_add(top.wrapping_sub(position[1]));
    Some(BitmapCopy {
        destination,
        source: PixelRect([
            source_x,
            source_y,
            source_x.wrapping_add(right.wrapping_sub(left)),
            source_y.wrapping_add(bottom.wrapping_sub(top)),
        ]),
        source_color_key,
    })
}

///4015b3 loads the same eight source bytes once per row and stores that pair
///of DWORDs eight times. It advances source by8 and destination by its pitch.
///Validate both complete spans before writing caller-owned storage.
pub(super) fn expand_gradient_rows(
    source: &[u8],
    destination: &mut [u8],
    pitch: usize,
    rows: usize,
) -> Result<(), String> {
    let needed_source = rows
        .checked_mul(8)
        .ok_or("Gradient source size overflow.")?;
    let needed_destination = if rows == 0 {
        0
    } else {
        (rows - 1)
            .checked_mul(pitch)
            .and_then(|value| value.checked_add(64))
            .ok_or("Gradient destination size overflow.")?
    };
    if pitch < 64 || source.len() < needed_source || destination.len() < needed_destination {
        return Err(
            "The gradient expansion requires eight source and64 destination bytes per row."
                .to_owned(),
        );
    }
    for row in 0..rows {
        let source = &source[row * 8..row * 8 + 8];
        let destination = &mut destination[row * pitch..row * pitch + 64];
        for group in destination.as_chunks_mut::<8>().0 {
            group.copy_from_slice(source);
        }
    }
    Ok(())
}
