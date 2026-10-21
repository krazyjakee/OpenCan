//! Crate43bf10 candidate grammar;402a10 insertion and402a90 thresholds.
pub const CRATE_CANDIDATE_CAPACITY: usize = 49;

pub const CRATE_PRIORITY_FLAGS: [bool; 49] = {
    let mut flags = [false; 49];
    flags[19] = true;
    flags[20] = true;
    flags[39] = true;
    flags[43] = true;
    flags
};

///The sentinel belongs to the crate grammar; it is never a weapon selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrateChoice {
    Sentinel,
    Weapon(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrateCandidateError {
    InvalidWeapon(u32),
    InvalidTeam(u32),
    WeightOverflow,
}

///Inputs from the current team's actual physical inventory and checked GAME
///settings. Eligibility/priority predicates are supplied by their one owner;
///this module neither invents a WEP alias nor repeats403b50/403bc0.
pub struct CrateCandidateInputs<'a> {
    pub inventory: &'a [u8; 49],
    pub weights: &'a [i32; 49],
    pub priority_flags: &'a [bool; 49],
    pub priority_phase: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateCandidates {
    entries: [(CrateChoice, i32); CRATE_CANDIDATE_CAPACITY],
    len: usize,
}
impl Default for CrateCandidates {
    fn default() -> Self {
        Self {
            entries: [(CrateChoice::Sentinel, 0); CRATE_CANDIDATE_CAPACITY],
            len: 0,
        }
    }
}
impl CrateCandidates {
    pub fn entries(&self) -> &[(CrateChoice, i32)] {
        &self.entries[..self.len]
    }

    ///402a10 ignores nonpositive weights, duplicate IDs and a full list.
    pub fn insert(
        &mut self,
        choice: CrateChoice,
        weight: i32,
    ) -> Result<bool, CrateCandidateError> {
        if let CrateChoice::Weapon(id) = choice
            && !(1..=48).contains(&id)
        {
            return Err(CrateCandidateError::InvalidWeapon(u32::from(id)));
        }
        if weight < 1
            || self.len == CRATE_CANDIDATE_CAPACITY
            || self
                .entries()
                .iter()
                .any(|(existing, _)| *existing == choice)
        {
            return Ok(false);
        }
        self.entries[self.len] = (choice, weight);
        self.len += 1;
        Ok(true)
    }

    pub fn ordinary(input: CrateCandidateInputs<'_>) -> Result<Self, CrateCandidateError> {
        let mut pool = Self::default();
        for raw in 1..=48 {
            if (input.inventory[raw] as i8) < 0 {
                continue;
            }
            let weight = if input.priority_phase && input.priority_flags[raw] {
                400
            } else {
                input.weights[raw]
            };
            pool.insert(CrateChoice::Weapon(raw as u8), weight)?;
        }
        Ok(pool)
    }

    ///Caller evaluates the existing special_pool_entry against the complete
    ///terrain scalar and descriptor4c. Sentinel is inserted first at weight1.
    pub fn special(mut eligible: impl FnMut(u32) -> bool) -> Self {
        let mut pool = Self::default();
        pool.entries[0] = (CrateChoice::Sentinel, 1);
        pool.len = 1;
        for raw in 1..=48 {
            if eligible(raw) {
                pool.entries[pool.len] = (CrateChoice::Weapon(raw as u8), 1);
                pool.len += 1;
            }
        }
        pool
    }

    ///The original receives draw>>8 and masks it to16bits. It compares
    ///against cumulative16.16 thresholds, never draw modulo the weight total.
    ///The normal byte/400-weight domain fits signed32 arithmetic. Unproved
    ///overflowing custom weights are diagnosed before division or selection.
    pub fn select(&self, argument: u32) -> Result<Option<CrateChoice>, CrateCandidateError> {
        if self.len == 0 {
            return Ok(None);
        }
        let total = self
            .entries()
            .iter()
            .try_fold(0_i32, |total, (_, weight)| {
                total
                    .checked_add(*weight)
                    .ok_or(CrateCandidateError::WeightOverflow)
            })?;
        let mut cumulative = 0_i32;
        for &(choice, weight) in self.entries() {
            cumulative = cumulative
                .checked_add(weight)
                .ok_or(CrateCandidateError::WeightOverflow)?;
            let scaled = cumulative
                .checked_mul(65536)
                .ok_or(CrateCandidateError::WeightOverflow)?;
            if (argument & 0xffff) < (scaled / total) as u32 {
                return Ok(Some(choice));
            }
        }
        Ok(None)
    }
}
