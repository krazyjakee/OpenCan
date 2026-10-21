//! Exact selected layer call words emitted by `45ab20`.
//!
//! Retain the caller's mixed-depth arguments and opaque resource flags. The
//! queue/graphics adapter must bind them before assigning pixel projection,
//! repetition, clipping or sort semantics; those are not guessed here.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LayerCall {
    ///45cec0 arguments in call order, after the receiver. Signed fixed words
    ///retain all their bits. The last two words are resource flags and phase.
    pub(super) words: [u32; 8],
}

impl LayerCall {
    ///The complete `40f0b0` writer, after the forwarding `45cec0` call.
    ///Both depths, as well as X/Y, lose their low sixteen bits here. The mode
    ///word moves ahead of those coordinates in the retained tag4 packet.
    pub(super) fn packet(self) -> [u32; 9] {
        let [
            order,
            x,
            y,
            first_depth,
            second_depth,
            mode,
            resource,
            phase,
        ] = self.words;
        [
            4,
            order,
            mode,
            x & 0xffff_0000,
            y & 0xffff_0000,
            first_depth & 0xffff_0000,
            second_depth & 0xffff_0000,
            resource,
            phase,
        ]
    }
}

pub(super) fn layer_calls(
    detail: i32,
    waterline: i32,
    surface_phase: u32,
) -> [Option<LayerCall>; 6] {
    let mut calls = [None; 6];
    for (index, call) in calls.iter_mut().enumerate() {
        let band = -40 + index as i32 * 20;
        let ordinal = index as i32 - 2;
        let depth = (-50_i32 + index as i32 * 20).wrapping_shl(16);
        let phase_offset = (-26214_i32).wrapping_add(index as i32 * 13107);
        let phase = surface_phase.wrapping_add(phase_offset as u32) & 0xffff;
        let (order, y, resource, phase) = if band <= 0 {
            if detail == 0 && band != 0 {
                continue;
            }
            (
                0x20000_i32.wrapping_add(ordinal),
                waterline
                    .wrapping_sub(band)
                    .wrapping_sub(4)
                    .wrapping_shl(16),
                0x10001,
                phase,
            )
        } else if detail >= 2 && band < 60 {
            (
                0x160000_i32.wrapping_add(ordinal),
                waterline
                    .wrapping_sub(band)
                    .wrapping_sub(4)
                    .wrapping_shl(16),
                0x10001,
                phase,
            )
        } else if detail >= 5 && band == 60 {
            //The source uses its retained732px starting word minus20px per
            //iteration, then minus60px. This background anchor is not water Y.
            (
                0x160010_i32.wrapping_add(ordinal),
                572_i32 << 16,
                0x10002,
                0,
            )
        } else {
            continue;
        };
        *call = Some(LayerCall {
            words: [
                order as u32,
                960 << 16,
                y as u32,
                0,
                depth as u32,
                1,
                resource,
                phase,
            ],
        });
    }
    calls
}
