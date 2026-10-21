use crate::random::GameRandom;
use crate::world_objects::{CrateCandidateError, CrateCandidates, CrateChoice};

/// Original455c60's ordered weighted list, using the same checked402a90
/// thresholds as ordinary crate selection. The list belongs to one search
/// group, not to the team's authoritative inventory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuWeaponPool {
    entries: [(u8, i32); 49],
    len: usize,
}

impl CpuWeaponPool {
    /// `order` is a recovered original group without its zero terminator.
    /// `weights` are the checked full descriptor1d8 words. The live full-word
    /// inventory is weighted as20 when negative; positive stock is capped at20, then one
    /// is added. Empty stock is excluded and is never granted by this list.
    pub fn new(
        order: &[u8],
        inventory: &[i32; 49],
        weights: &[i32; 49],
    ) -> Result<Self, CrateCandidateError> {
        let mut out = Self {
            entries: [(0, 0); 49],
            len: 0,
        };
        for &physical in order {
            if !(1..=48).contains(&physical) {
                return Err(CrateCandidateError::InvalidWeapon(u32::from(physical)));
            }
            let stock = inventory[usize::from(physical)];
            if stock == 0
                || out.len == out.entries.len()
                || out.entries[..out.len].iter().any(|&(id, _)| id == physical)
            {
                continue;
            }
            let quantity = if stock < 0 { 20 } else { stock.min(20) };
            let weight = weights[usize::from(physical)].wrapping_mul(quantity + 1);
            if weight > 0 {
                out.entries[out.len] = (physical, weight);
                out.len += 1;
            }
        }
        Ok(out)
    }

    pub fn entries(&self) -> &[(u8, i32)] {
        &self.entries[..self.len]
    }

    ///455c60 draws BEFORE calling selection, including the empty-list attempt.
    ///402b20 replaces the selected entry with the last entry; preserving that
    ///order matters for the next draw. The caller retains the resulting local
    ///state even when no weapon can be selected.
    pub fn take(
        &mut self,
        local_random: &mut GameRandom,
    ) -> Result<Option<u8>, CrateCandidateError> {
        let draw = local_random.next_u32();
        let mut candidates = CrateCandidates::default();
        for &(physical, weight) in self.entries() {
            candidates.insert(CrateChoice::Weapon(physical), weight)?;
        }
        let Some(CrateChoice::Weapon(physical)) = candidates.select(draw >> 8)? else {
            return Ok(None);
        };
        let index = self
            .entries()
            .iter()
            .position(|&(id, _)| id == physical)
            .expect("selection comes from the same retained list");
        self.len -= 1;
        self.entries[index] = self.entries[self.len];
        self.entries[self.len] = (0, 0);
        Ok(Some(physical))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_uses_real_signed_stock_and_keeps_unavailable_weapon_absent() {
        let mut inventory = [0; 49];
        inventory[1] = 1;
        inventory[5] = -1;
        let mut weights = [1; 49];
        weights[5] = 3;
        let pool = CpuWeaponPool::new(&[1, 2, 5, 1], &inventory, &weights).unwrap();
        assert_eq!(pool.entries(), &[(1, 2), (5, 63)]);
        assert_eq!(inventory[2], 0);
        assert_eq!(inventory[5], -1);
    }

    #[test]
    fn empty_attempt_still_draws_and_selected_entry_is_replaced_by_the_last() {
        let mut inventory = [0; 49];
        inventory[1] = 1;
        inventory[2] = 1;
        inventory[5] = 1;
        let mut pool = CpuWeaponPool::new(&[1, 2, 5], &inventory, &[1; 49]).unwrap();
        let mut random = GameRandom::new(0);
        assert_eq!(pool.take(&mut random).unwrap(), Some(2));
        assert_eq!(pool.entries(), &[(1, 2), (5, 2)]);
        pool.take(&mut random).unwrap();
        pool.take(&mut random).unwrap();
        assert_eq!(pool.take(&mut random).unwrap(), None);
        assert_eq!(random.state(), 2_868_466_484);
    }
}
