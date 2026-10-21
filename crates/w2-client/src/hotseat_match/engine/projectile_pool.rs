//! Shared task backing for bodies, flames, Sparks, debris and world objects.
//!
//! The original task allocator never refuses. `451950` calls `451680` on the
//! startup heap (`451620(0x900000)`), then clears the block without a null
//! test. For a nonzero size `451680` reuses an exact-size free block or
//! bump-allocates `base+used` without comparing the capacity. Every admitted
//! constructor therefore exists, including direct-ring Sparks beyond any Rust
//! storage size. Exceeding the 0x900000-byte arena corrupts memory; it is not
//! defined original behaviour.
//!
//! The smallest task allocation is 0x80 bytes plus the 0x14 header, so no
//! original-defined state holds more than 0x900000/148 live task objects.
//! This pool keeps the 512-slot prefix (slot numbers, key spaces and canonical
//! projection unchanged) and extends on demand up to that bound.
use super::MatchProjectile;
use core::ops::{Deref, DerefMut};
use w2_sim::hotseat_match::MATCH_WORMS;

/// Retained slot prefix. Slot numbers, grave keys and projection layout of
/// every state that fits it are unchanged.
pub const MAX_MATCH_PROJECTILES: usize = 512;
/// 0x900000 arena bytes / 148 bytes per smallest task (0x80 + 0x14 header).
pub const MAX_PROJECTILE_POOL: usize = 0x900000 / (0x80 + 0x14);
/// Reaching the bound leaves original-defined behaviour; it is never a
/// silent non-admission of an authoritative child.
pub const POOL_BOUND: &str =
    "The shared task registry is full at the original 0x900000-byte task arena bound.";

/// Combined entity keys: actors, the projectile prefix, graves and the
/// terrain shape keep their existing values. Extension slots follow them.
pub const TERRAIN_KEY: usize = MATCH_WORMS + MAX_MATCH_PROJECTILES + MATCH_WORMS;
const EXTENSION_KEY_BASE: usize = TERRAIN_KEY + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityKey {
    Actor(usize),
    Projectile(usize),
    Grave(usize),
    Terrain,
}

pub const fn projectile_key(slot: usize) -> usize {
    if slot < MAX_MATCH_PROJECTILES {
        MATCH_WORMS + slot
    } else {
        EXTENSION_KEY_BASE + slot - MAX_MATCH_PROJECTILES
    }
}

pub const fn entity_key(key: usize) -> EntityKey {
    if key < MATCH_WORMS {
        EntityKey::Actor(key)
    } else if key < MATCH_WORMS + MAX_MATCH_PROJECTILES {
        EntityKey::Projectile(key - MATCH_WORMS)
    } else if key < TERRAIN_KEY {
        EntityKey::Grave(key - MATCH_WORMS - MAX_MATCH_PROJECTILES)
    } else if key == TERRAIN_KEY {
        EntityKey::Terrain
    } else {
        EntityKey::Projectile(key - EXTENSION_KEY_BASE + MAX_MATCH_PROJECTILES)
    }
}

pub const fn is_projectile_key(key: usize) -> bool {
    matches!(entity_key(key), EntityKey::Projectile(slot) if slot < MAX_PROJECTILE_POOL)
}

///A grave's registry key. Graves persist without an appearance serial.
pub const fn grave_key(slot: usize) -> usize {
    MATCH_WORMS + MAX_MATCH_PROJECTILES + slot
}

///Registry bodies that own a virtual48 contact handle: projectiles and graves.
pub const fn is_audio_entity_key(key: usize) -> bool {
    is_projectile_key(key)
        || matches!(entity_key(key), EntityKey::Grave(slot) if slot < MATCH_WORMS)
}

#[derive(Clone, Debug)]
pub struct ProjectilePool(Vec<Option<MatchProjectile>>, usize);

impl Default for ProjectilePool {
    fn default() -> Self {
        Self::new()
    }
}

impl ProjectilePool {
    pub fn new() -> Self {
        Self(vec![None; MAX_MATCH_PROJECTILES], MAX_PROJECTILE_POOL)
    }

    /// The lowest free slot, as before. Only when every slot is live does the
    /// pool extend by one slot; `None` only beyond the original-defined bound.
    pub fn free_slot(&mut self) -> Option<usize> {
        if let Some(slot) = self.0.iter().position(Option::is_none) {
            return Some(slot);
        }
        if self.0.len() >= self.1 {
            return None;
        }
        self.0.push(None);
        Some(self.0.len() - 1)
    }

    /// Slots a constructor can still obtain without exceeding the bound.
    pub fn available(&self) -> usize {
        self.0.iter().filter(|entry| entry.is_none()).count() + self.1.saturating_sub(self.0.len())
    }

    /// Rollback fixtures exercise the bound failure without constructing
    /// tens of thousands of real tasks; production always uses the arena bound.
    #[cfg(test)]
    pub fn set_bound(&mut self, bound: usize) {
        assert!((MAX_MATCH_PROJECTILES..=MAX_PROJECTILE_POOL).contains(&bound));
        self.1 = bound;
    }

    /// Candidate scan length: unchanged (actors, prefix, graves) until the
    /// pool extends; the terrain key then decodes to no candidate.
    pub fn key_count(&self) -> usize {
        if self.0.len() <= MAX_MATCH_PROJECTILES {
            TERRAIN_KEY
        } else {
            projectile_key(self.0.len() - 1) + 1
        }
    }

    /// Logical content: trailing free extension slots carry no state.
    fn live_len(&self) -> usize {
        self.0
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |last| last + 1)
            .max(MAX_MATCH_PROJECTILES)
    }

    /// Projection order: every prefix slot, then live extension slots only.
    pub fn canonical_slots(&self) -> impl Iterator<Item = (usize, &Option<MatchProjectile>)> {
        self.0
            .iter()
            .enumerate()
            .filter(|(slot, entry)| *slot < MAX_MATCH_PROJECTILES || entry.is_some())
    }
}

impl PartialEq for ProjectilePool {
    fn eq(&self, other: &Self) -> bool {
        self.0[..self.live_len()] == other.0[..other.live_len()]
    }
}

impl Deref for ProjectilePool {
    type Target = [Option<MatchProjectile>];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ProjectilePool {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Eq for ProjectilePool {}
