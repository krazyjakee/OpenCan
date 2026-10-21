//! Frontend roster order retained independently of gameplay random streams.
use super::CheckedHotseatSetup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartOrder {
    /// Zero selects the recovered frontend order. Positive values are the
    /// deliberate reproducibility override in constructor/selector order.
    pub explicit_first_team: u8,
    pub frontend_seed: Option<u32>,
    pub frontend_state: Option<u32>,
    /// Runtime ordinal -> original compacted constructor ordinal.
    pub constructor_ordinals: [u8; 6],
    pub starting_index: u8,
}

/// The original next-round caller keeps the prepared permutation and advances
/// its zero-based first-team byte. Reusing an accepted start is an explicit
/// modern reproducibility policy, distinct from that normal advance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartOrderRequest {
    pub initial_seed: u32,
    pub starting_index: u8,
}

impl StartOrderRequest {
    pub fn for_rematch(series: &w2_app::round_series::RoundSeries, reuse_seed: bool) -> Self {
        let teams = series.initial_session().draft().teams.len();
        let mut advances = series
            .rounds()
            .iter()
            .filter(|round| {
                matches!(
                    round.seed_policy(),
                    w2_app::round_series::RoundSeedPolicy::Continue(w2_app::RematchSeed::Explicit(
                        _
                    ))
                )
            })
            .count();
        advances += usize::from(!reuse_seed);
        Self {
            initial_seed: series.initial_session().seed().value,
            starting_index: (advances % teams.max(1)) as u8,
        }
    }
}

impl StartOrder {
    pub(super) const fn pending(explicit_first_team: u8) -> Self {
        Self {
            explicit_first_team,
            frontend_seed: None,
            frontend_state: None,
            constructor_ordinals: [0; 6],
            starting_index: 0,
        }
    }
}

impl CheckedHotseatSetup {
    pub(super) fn prepare_start_order(
        &mut self,
        seed: u32,
        continuation: Option<StartOrderRequest>,
    ) -> Result<(), String> {
        let count = self.teams.len();
        let mut order = (0..count).collect::<Vec<_>>();
        if self.start_order.explicit_first_team == 0 {
            let shuffle_seed = continuation.map_or(seed, |request| request.initial_seed);
            let starting_index = continuation.map_or(0, |request| request.starting_index);
            if usize::from(starting_index) >= count {
                return Err(
                    "The retained starting-team index exceeds the registered roster.".into(),
                );
            }
            let mut frontend = w2_content::FrontendRandom::new(shuffle_seed);
            w2_content::roster_shuffle::shuffle_roster(&mut frontend, shuffle_seed, &mut order)
                .map_err(|error| format!("The frontend roster order is unavailable: {error:?}"))?;
            self.start_order.frontend_seed = Some(shuffle_seed);
            self.start_order.frontend_state = Some(frontend.state());
            self.start_order.starting_index = starting_index;
            self.turn.previous_team = if starting_index == 0 {
                count as u8
            } else {
                starting_index
            };
        }
        let teams = self.teams.clone();
        let roster = self.roster;
        let inventories = self.initial_inventories;
        // CPU admission and retained constructor skill belong to the SAME
        // selected team as its roster and stock, including mission shuffle.
        let cpu_order = self.cpu.as_ref().map(|cpu| (cpu.team_bytes, cpu.profiles));
        let stocks = self
            .weapons
            .iter()
            .map(|weapon| weapon.ammo)
            .collect::<Vec<_>>();
        for (runtime, constructor) in order.into_iter().enumerate() {
            self.teams[runtime] = teams[constructor].clone();
            self.teams[runtime].raw_team = runtime as u8 + 1;
            self.roster.counts[runtime] = roster.counts[constructor];
            self.roster.health[runtime] = roster.health[constructor];
            self.initial_inventories[runtime] = inventories[constructor];
            if let (Some(cpu), Some((bytes, profiles))) = (self.cpu.as_mut(), cpu_order) {
                cpu.team_bytes[runtime] = bytes[constructor];
                cpu.profiles[runtime] = profiles[constructor];
            }
            for (weapon, stock) in self.weapons.iter_mut().zip(&stocks) {
                weapon.ammo[runtime] = stock[constructor];
            }
            self.start_order.constructor_ordinals[runtime] = constructor as u8;
        }
        Ok(())
    }
}
