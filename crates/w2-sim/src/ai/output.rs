/// One original CPU output packet. `words` retains the actual payload order;
/// `len` counts words, not bytes. These are gameplay messages, not UI keys.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuPacket {
    pub tag: u32,
    pub words: [u32; 5],
    pub len: u8,
}

impl CpuPacket {
    fn movement(tag: u32, team: u32) -> Self {
        Self {
            tag,
            words: [team, 0, 0, 0, 0],
            len: 1,
        }
    }

    fn selection(team: u32, worm: u32, physical: u32) -> Self {
        Self {
            tag: 0x412,
            words: [team, worm, physical, 1, 0],
            len: 4,
        }
    }

    fn fuse(team: u32, worm: u32, seconds: i32) -> Self {
        Self {
            tag: 0x40e,
            words: [team, worm, seconds.wrapping_sub(1) as u32, 0, 0],
            len: 3,
        }
    }
}

/// At most three ordered messages are produced by one `457c10` action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuPackets {
    packets: [CpuPacket; 3],
    len: u8,
}

impl CpuPackets {
    pub fn as_slice(&self) -> &[CpuPacket] {
        &self.packets[..usize::from(self.len)]
    }
}

/// The original retained output words needed by event `3ea` in `457c10`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CpuAction {
    pub code: i32,
    pub physical: u32,
    pub fuse_seconds: i32,
    pub target_pixels: [i32; 2],
    pub target_word: u32,
}

impl CpuAction {
    /// Expand one decision with its current physical owner. Unknown/inert codes
    /// enqueue nothing, exactly as the original switch; a planner must never
    /// substitute one of them for an unsupported decision.
    pub fn packets(self, team: u32, worm: u32) -> CpuPackets {
        let mut out = CpuPackets {
            packets: [CpuPacket::movement(0, 0); 3],
            len: 0,
        };
        let mut push = |packet| {
            out.packets[usize::from(out.len)] = packet;
            out.len += 1;
        };
        let movement = |tag| CpuPacket::movement(tag, team);
        match self.code {
            -3 => {
                push(movement(0x404));
                push(movement(0x405));
                push(movement(0x405));
            }
            -2 => {
                push(movement(0x403));
                push(movement(0x405));
            }
            -1 => push(movement(0x3ff)),
            1 => push(movement(0x400)),
            2 => {
                push(movement(0x404));
                push(movement(0x405));
            }
            3 => {
                push(movement(0x403));
                push(movement(0x405));
                push(movement(0x405));
            }
            0x64 => push(movement(0x409)),
            0x65 => push(movement(0x406)),
            0x66 => push(movement(0x403)),
            0x67 => push(movement(0x404)),
            0x68 => push(movement(0x407)),
            0x69 => push(movement(0x408)),
            0x6a => {
                push(movement(0x407));
                push(movement(0x408));
            }
            0x6b => push(CpuPacket::fuse(team, worm, self.fuse_seconds)),
            0x6c => push(CpuPacket::selection(team, worm, self.physical)),
            0x6d => {
                push(CpuPacket::selection(team, worm, self.physical));
                push(CpuPacket::fuse(team, worm, self.fuse_seconds));
            }
            0x6e => {
                push(CpuPacket::selection(team, worm, self.physical));
                let packed = u32::from(self.target_pixels[0] as u16)
                    | (u32::from(self.target_pixels[1] as u16) << 16);
                push(CpuPacket {
                    tag: 0x411,
                    words: [team, worm, packed, self.target_word, 0],
                    len: 5,
                });
            }
            0x6f => push(movement(0x41e)),
            0x70 => push(movement(0x401)),
            0x71 => push(movement(0x402)),
            _ => {}
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_double_jump_and_selection_before_fuse_or_target() {
        let action = CpuAction {
            code: -3,
            ..CpuAction::default()
        };
        let packets = action.packets(6, 8);
        assert_eq!(packets.as_slice().len(), 3);
        assert_eq!(
            packets.packets.map(|packet| packet.tag),
            [0x404, 0x405, 0x405]
        );
        let action = CpuAction {
            code: 0x6d,
            physical: 5,
            fuse_seconds: 3,
            target_pixels: [-1, 0x12345],
            target_word: 0x8000_0000,
        };
        let packets = action.packets(6, 8);
        assert_eq!(
            packets.as_slice(),
            [
                CpuPacket {
                    tag: 0x412,
                    words: [6, 8, 5, 1, 0],
                    len: 4
                },
                CpuPacket {
                    tag: 0x40e,
                    words: [6, 8, 2, 0, 0],
                    len: 3
                },
            ]
        );
        let packets = CpuAction {
            code: 0x6e,
            ..action
        }
        .packets(6, 8);
        assert_eq!(
            packets.as_slice()[1],
            CpuPacket {
                tag: 0x411,
                words: [6, 8, 0x2345_ffff, 0x8000_0000, 0],
                len: 5,
            }
        );
        let target = crate::homing_weapons::WorldTarget::from_original_packet(
            packets.as_slice()[1].words[2],
        );
        assert_eq!(
            target.point(),
            crate::ground_step::GroundPosition::new(-65536, 0x2345_0000)
        );
        assert!(crate::homing_weapons::WorldTarget::checked(target.point(), 1920, 856).is_none());
    }
}
