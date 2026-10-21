//! Observations of the exact4157d0 accounting branches. The same committed423
//! notice supplies removed health and its post-write zero test. Persistent
//! Results counts and the separate per-worm68 read-clear caption count share
//! this staged owner. Neither reads later health or changes replay's global
//! counters, simulation, RNG or the turn owner.
pub(crate) mod results;
use crate::hotseat_match::CheckedHotseatSetup;
use w2_app::round_series::WormDamageCounts;
use w2_app::round_series::WormRoundDamage;
use w2_sim::worm_damage::WormDamageNotification;

///Controller4f4..528 written by439320 on the SAME guarded423 notice as
///4157d0 and cleared together by439400. Teams are raw physical words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TurnDamage {
    ///4f4: notices whose victim415a50 health reads zero after the write.
    pub kills: i32,
    ///4f8: wrapping sum of every admitted removed amount.
    pub damage: i32,
    ///510: attacker team when the attacker's415e80 owner is this victim.
    pub revenge_team: u32,
    ///514: attacker team after damaging another worm of the same team.
    pub traitor_team: u32,
    ///518: attacker team after damaging the attacker itself.
    pub self_team: u32,
    ///524/528: the first strictly greatest amount and its victim team.
    pub greatest_amount: i32,
    pub greatest_team: u32,
}

impl TurnDamage {
    pub(crate) fn words(&self) -> [u32; 7] {
        [
            self.kills as u32,
            self.damage as u32,
            self.revenge_team,
            self.traitor_team,
            self.self_team,
            self.greatest_amount as u32,
            self.greatest_team,
        ]
    }
}

///Per-worm cells written only by439400:416000(-564),416040(-560),
///416100(-54c) and416150(-548).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TurnRecords {
    pub attacks: i32,
    pub missed_attacks: i32,
    pub greatest_kills: i32,
    pub greatest_damage: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MatchStatistics {
    counts: [u8; 6],
    rows: [WormDamageCounts; 48],
    initial_health: [i32; 48],
    pending_other_team_zero_health: [i32; 48],
    ///4157d0 opposing-team branch writes the two words read by415e80.
    last_opposing_owner: [[u32; 2]; 48],
    previous_actor: [u32; 2],
    turn_damage: TurnDamage,
    turn_records: [TurnRecords; 48],
    pub(crate) results: results::Progress,
    error: Option<String>,
}

impl MatchStatistics {
    pub(crate) fn new(setup: &CheckedHotseatSetup) -> Self {
        Self {
            counts: setup.roster.counts,
            rows: [WormDamageCounts::default(); 48],
            initial_health: core::array::from_fn(|slot| {
                i32::from(setup.roster.health[slot / 8][slot % 8])
            }),
            //415540 zeros configured worm68 (the four bytes at its worm
            //name pointer6c minus4); inactive physical cells are inaccessible.
            pending_other_team_zero_health: [0; 48],
            last_opposing_owner: [[0; 2]; 48],
            previous_actor: [0, 0],
            turn_damage: TurnDamage::default(),
            turn_records: [TurnRecords::default(); 48],
            results: results::Progress::default(),
            error: None,
        }
    }

    fn slot(&self, actor: [u32; 2]) -> Result<usize, &'static str> {
        let team = actor[0]
            .checked_sub(1)
            .filter(|&team| team < 6)
            .ok_or("Statistics notice has an unsupported physical team identity.")?
            as usize;
        let worm = actor[1]
            .checked_sub(1)
            .filter(|&worm| worm < u32::from(self.counts[team]))
            .ok_or("Statistics notice has an unsupported physical worm identity.")?
            as usize;
        Ok(team * 8 + worm)
    }

    fn observe(
        &mut self,
        prior: [u32; 2],
        notice: WormDamageNotification,
    ) -> Result<(), &'static str> {
        let words = notice.payload_words();
        //439c80 guards the WHOLE4157d0 call. Full6d suppresses this accounting;
        //a high-word alias does not. Never substitute the next selected owner.
        if prior[0] == 0 || prior[1] == 0 || words[3] == 0 {
            return Ok(());
        }
        let victim = self.slot([words[0], words[1]])?;
        let owner = self.slot(prior)?;
        let amount = words[2] as i32;
        self.rows[victim].received = self.rows[victim].received.wrapping_add(amount);
        let row = &mut self.rows[owner];
        if words[0] == prior[0] {
            row.same_team_removed = row.same_team_removed.wrapping_add(amount);
            if notice.health_after() == 0 {
                row.same_team_zero_health = row.same_team_zero_health.wrapping_add(1);
            }
        } else {
            self.last_opposing_owner[victim] = prior;
            row.other_team_removed = row.other_team_removed.wrapping_add(amount);
            if notice.health_after() == 0 {
                row.other_team_zero_health = row.other_team_zero_health.wrapping_add(1);
                //4158c4 increments68 after the opposing-team zero-health
                //branch. Friendly/self deaths never enter this caption count.
                self.pending_other_team_zero_health[owner] =
                    self.pending_other_team_zero_health[owner].wrapping_add(1);
            }
        }
        //439320 follows4157d0 inside the same guarded423 branch.
        let turn = &mut self.turn_damage;
        if turn.greatest_team == 0 || turn.greatest_amount < amount {
            turn.greatest_amount = amount;
            turn.greatest_team = words[0];
        }
        //415e80 reads the attacker's owner AFTER4157d0's victim write.
        if self.last_opposing_owner[owner] == [words[0], words[1]] {
            turn.revenge_team = prior[0];
        }
        if prior[0] == words[0] {
            if prior[1] == words[1] {
                turn.self_team = prior[0];
            } else {
                turn.traitor_team = prior[0];
            }
        }
        turn.damage = turn.damage.wrapping_add(amount);
        if notice.health_after() == 0 {
            turn.kills = turn.kills.wrapping_add(1);
        }
        Ok(())
    }

    pub(crate) fn turn_damage(&self) -> TurnDamage {
        self.turn_damage
    }

    pub(crate) fn clear_turn_damage(&mut self) {
        self.turn_damage = TurnDamage::default();
    }

    ///439400's prefix for the retained48c/490 owner when4fc is set.
    pub(crate) fn record_attack_turn(&mut self, owner: [u32; 2]) -> Result<(), String> {
        let slot = self.slot(owner)?;
        let damage = self.turn_damage;
        let record = &mut self.turn_records[slot];
        record.attacks = record.attacks.wrapping_add(1);
        if damage.damage == 0 {
            record.missed_attacks = record.missed_attacks.wrapping_add(1);
        }
        record.greatest_kills = record.greatest_kills.max(damage.kills);
        record.greatest_damage = record.greatest_damage.max(damage.damage);
        Ok(())
    }

    ///The SAME staged4157d0 owner consumes real notice boundaries before
    ///438e00 selects the next worm. Manual41e switches48c/490 without Started.
    pub(crate) fn stage_notices(
        &mut self,
        health: &[(usize, w2_sim::worm_movement::MovementHealthRequest)],
        switches: &[(usize, [u32; 2])],
        end: Option<usize>,
    ) -> Result<(), String> {
        let mut cursor = 0;
        for (index, owner) in switches
            .iter()
            .copied()
            .chain(end.map(|index| (index, [0, 0])))
        {
            if index < cursor || index > health.len() {
                return Err(
                    "The statistics owner boundary is outside its ordered notices.".to_owned(),
                );
            }
            for (_, request) in &health[cursor..index] {
                self.observe(self.previous_actor, request.notification)?;
            }
            if owner != [0, 0] {
                self.slot(owner)?;
            }
            self.previous_actor = owner;
            cursor = index;
        }
        for (_, request) in &health[cursor..] {
            self.observe(self.previous_actor, request.notification)?;
        }
        Ok(())
    }

    pub(crate) fn set_owner(&mut self, owner: [u32; 2]) -> Result<(), String> {
        self.slot(owner)?;
        self.previous_actor = owner;
        Ok(())
    }

    ///415e80 returns the last opposing physical owner, not world coordinates.
    pub(crate) fn cpu_focus(&self, team: u8, worm: u8) -> Result<Option<[u8; 2]>, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let slot = self.slot([u32::from(team), u32::from(worm)])?;
        let owner = self.last_opposing_owner[slot];
        if owner == [0, 0] {
            return Ok(None);
        }
        self.slot(owner)?;
        Ok(Some(owner.map(|word| word as u8)))
    }

    pub(crate) fn intelligent_words(&self, team: u8, worm: u8) -> Result<[i32; 3], String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let slot = self.slot([u32::from(team), u32::from(worm)])?;
        let row = self.rows[slot];
        Ok([
            self.initial_health[slot],
            row.same_team_removed,
            row.other_team_removed,
        ])
    }

    ///Original415a10 sums the same per-worm64 received-damage words written
    ///by4157d0, including removed worms. It is neither current health nor a
    ///CPU/team flag. The32-bit ADD wraps over exactly the registered count.
    pub(crate) fn team_received_damage(&self, team: u32) -> Result<i32, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let index = team
            .checked_sub(1)
            .filter(|&index| (index as usize) < self.counts.len())
            .ok_or("The received-damage query has an unsupported team identity.")?
            as usize;
        let count = usize::from(self.counts[index]);
        if !(1..=8).contains(&count) {
            return Err("The received-damage query has no admitted team roster.".to_owned());
        }
        Ok(self.rows[index * 8..index * 8 + count]
            .iter()
            .fold(0_i32, |sum, row| sum.wrapping_add(row.received)))
    }

    ///415960 loads and clears one configured worm68. The controller owns
    ///when to consume it and applies its signed positive/clamp15 branches;
    ///this getter preserves the complete wrapping word, including negatives.
    pub(crate) fn take_pending_kills(&mut self, team: u32, worm: u32) -> Result<i32, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let slot = self.slot([team, worm])?;
        Ok(core::mem::take(
            &mut self.pending_other_team_zero_health[slot],
        ))
    }

    pub(crate) fn canonical_words(&self) -> Vec<u32> {
        let Self {
            counts,
            rows,
            initial_health,
            pending_other_team_zero_health,
            last_opposing_owner,
            previous_actor,
            turn_damage,
            turn_records,
            results: _,
            error,
        } = self;
        let mut words = vec![
            u32::from(counts[0]),
            u32::from(counts[1]),
            u32::from(counts[2]),
            u32::from(counts[3]),
            u32::from(counts[4]),
            u32::from(counts[5]),
            previous_actor[0],
            previous_actor[1],
            u32::from(error.is_some()),
        ];
        words.extend(initial_health.iter().map(|&value| value as u32));
        for row in rows {
            words.extend([
                row.received as u32,
                row.other_team_removed as u32,
                row.same_team_removed as u32,
                row.other_team_zero_health as u32,
                row.same_team_zero_health as u32,
            ]);
        }
        //Append without changing published persistent/accounting word order.
        words.extend(
            pending_other_team_zero_health
                .iter()
                .map(|&value| value as u32),
        );
        words.extend(last_opposing_owner.iter().flatten().copied());
        words.extend(turn_damage.words());
        for record in turn_records {
            words.extend([
                record.attacks as u32,
                record.missed_attacks as u32,
                record.greatest_kills as u32,
                record.greatest_damage as u32,
            ]);
        }
        words
    }

    ///Same438fd0 accepted48c/490 and final43b430 attribution clear used by
    ///the observer. A failed statistics observation is unavailable, not a
    ///rotation-derived clock owner or a copied actor/controller state.
    pub(crate) fn attribution_owner(&self) -> Option<[u32; 2]> {
        (self.error.is_none() && self.previous_actor[0] != 0).then_some(self.previous_actor)
    }

    pub(crate) fn snapshot(&self, setup: &CheckedHotseatSetup) -> Option<Vec<WormRoundDamage>> {
        if self.error.is_some() {
            return None;
        }
        let mut rows = Vec::new();
        for team in &setup.teams {
            let physical = usize::from(team.raw_team.checked_sub(1)?);
            let count = *self.counts.get(physical)?;
            for worm in 1..=count {
                rows.push(WormRoundDamage {
                    team: team.app_id,
                    worm,
                    counts: self.rows[physical * 8 + usize::from(worm - 1)],
                });
            }
        }
        Some(rows)
    }
}
