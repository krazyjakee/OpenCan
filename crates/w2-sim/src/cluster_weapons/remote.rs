use crate::random::{GameRandomStream, GameRandomStreams};

/// Descriptor d4 (primary) /188 (secondary), copied to body344.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteSelector {
    None,
    Detonate,
    RandomFuse,
}

impl RemoteSelector {
    pub const fn from_word(word: u32) -> Option<Self> {
        match word {
            0 => Some(Self::None),
            1 => Some(Self::Detonate),
            2 => Some(Self::RandomFuse),
            _ => None,
        }
    }

    pub const fn word(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Detonate => 1,
            Self::RandomFuse => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteEffect {
    Ignored,
    /// Invoke the existing body virtual80(1), preserving its event chronology.
    RequestDetonation,
    /// Clear body32c and344 and replace body388 with this unsigned low-word
    /// remainder. The selector is consumed even when the new fuse is zero.
    ReplaceFuse {
        milliseconds: i32,
    },
}

/// The ordinary (non-animal mode)437cc0/40b branch. The caller supplies the
/// actual virtualf4 wet predicate; the complete wet word is not a bool field.
/// No stream is touched for a rejected owner, submerged body or selector1.
pub fn accept_remote_event(
    selector: &mut RemoteSelector,
    projectile_owner: u32,
    event_owner: u32,
    submerged: bool,
    random: &mut GameRandomStreams,
) -> RemoteEffect {
    if projectile_owner != event_owner || submerged {
        return RemoteEffect::Ignored;
    }
    match *selector {
        RemoteSelector::None => RemoteEffect::Ignored,
        RemoteSelector::Detonate => RemoteEffect::RequestDetonation,
        RemoteSelector::RandomFuse => {
            *selector = RemoteSelector::None;
            let draw = random.next_u32(GameRandomStream::State1138);
            RemoteEffect::ReplaceFuse {
                milliseconds: ((draw & 0xffff) % 500) as i32,
            }
        }
    }
}
