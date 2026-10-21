//!Immutable bitmap coordinate boundary, not a second native queue or camera.
//!40f150 floors screen x/y before the COMPLETE cached40f330 tag-one case
//!forwards them unchanged. In particular, screen HUD motion never acquires
//!world-camera subtraction or a render-cadence interpolation.

///Source pixel displacement between two screen packets. Each packet floors
///independently; flooring their difference would lose the source half-pixel
///baseline in45b560 and visibly change envelope transition boundaries.
pub(super) fn screen_bitmap_delta(position: i32, baseline: i32) -> i32 {
    let snap = |word: i32| word & !0xffff;
    (snap(position) >> 16).wrapping_sub(snap(baseline) >> 16)
}

///Unconditional40cf50 entry calculation, covered by saved query131. Source
///crop halves use signed truncation, not floating halves or arithmetic shifts.
///This is the placement PREFIX; it does not assign meanings to later flags or
///claim the missing flag-dependent clipping/draw tail.
pub(super) fn bitmap_crop_offset(crop: [i32; 4]) -> [i32; 2] {
    [
        crop[0].wrapping_sub(crop[2]) / 2,
        crop[1].wrapping_sub(crop[3]) / 2,
    ]
}

///Same covered entry stage after the existing40f150 source-pixel snap. The
///caller supplies its actual surface origin; no camera or viewport is retained.
pub(super) fn bitmap_prefix_origin(
    surface_origin: [i32; 2],
    position: [i32; 2],
    crop: [i32; 4],
) -> [i32; 2] {
    let offset = bitmap_crop_offset(crop);
    core::array::from_fn(|axis| {
        surface_origin[axis]
            .wrapping_add(offset[axis])
            .wrapping_add(screen_bitmap_delta(position[axis], 0))
    })
}
