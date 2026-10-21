/// The special-category predicate's positive physical identities. Ming Vase38
/// and Super Banana33 have independent ordinary scheme/deployment producers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialId {
    SalvationArmy,
    MbBomb,
    ConfusedSheepStrike,
    CarpetBomb,
    ClonedSheep,
    ConcreteDonkey,
    NuclearBomb,
    MagicBullet,
}

impl SpecialId {
    pub const ALL: [Self; 8] = [
        Self::SalvationArmy,
        Self::MbBomb,
        Self::ConfusedSheepStrike,
        Self::CarpetBomb,
        Self::ClonedSheep,
        Self::ConcreteDonkey,
        Self::NuclearBomb,
        Self::MagicBullet,
    ];

    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            35 => Some(Self::SalvationArmy),
            36 => Some(Self::MbBomb),
            39 => Some(Self::ConfusedSheepStrike),
            40 => Some(Self::CarpetBomb),
            43 => Some(Self::ClonedSheep),
            44 => Some(Self::ConcreteDonkey),
            47 => Some(Self::NuclearBomb),
            48 => Some(Self::MagicBullet),
            _ => None,
        }
    }

    pub const fn raw(self) -> u32 {
        match self {
            Self::SalvationArmy => 35,
            Self::MbBomb => 36,
            Self::ConfusedSheepStrike => 39,
            Self::CarpetBomb => 40,
            Self::ClonedSheep => 43,
            Self::ConcreteDonkey => 44,
            Self::NuclearBomb => 47,
            Self::MagicBullet => 48,
        }
    }

    /// Initialized full words64/68/6c, not a substitute for checking the
    /// current descriptor before admission. MB Bomb's260 must not narrow to4.
    pub const fn dispatch_words(self) -> [u32; 3] {
        match self {
            Self::SalvationArmy => [2, 0, 2],
            Self::MbBomb => [3, 260, 0],
            Self::ConfusedSheepStrike => [3, 0, 508],
            Self::CarpetBomb => [3, 0, 510],
            Self::ClonedSheep => [2, 1, 2],
            Self::ConcreteDonkey => [3, 0, 0],
            Self::NuclearBomb => [4, 15, 64],
            Self::MagicBullet => [1, 7, 2],
        }
    }
}
