///Actor event411's target words, independent of the actor's own position and
///the placement-admission decision. Direction2b8 and selector2bc stay distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainToolTarget {
    pub position: [i32; 2],
    pub direction_word: u32,
    pub variant_word: i32,
}

impl TerrainToolTarget {
    ///41a9a0 sign-extends BOTH shorts before shifting16; retain full following
    ///words without treating either as a task class or modulo rotation alias.
    pub const fn from_event(coordinates: u32, direction_word: u32, variant_word: i32) -> Self {
        Self {
            position: [
                ((coordinates as u16 as i16) as i32).wrapping_shl(16),
                (((coordinates >> 16) as u16 as i16) as i32).wrapping_shl(16),
            ],
            direction_word,
            variant_word,
        }
    }
}
