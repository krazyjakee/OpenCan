//! Recovered controller call metadata and the two retained warning words.
//! No second timer, physical registry or random-number owner is introduced.
//! The journal validates every returned source against the admitted roster.

use crate::StringErr;
use crate::hotseat_match::common_audio::{CommonCue, CommonCueDelivery, CommonCueSource};

fn queued(source: CommonCueSource, banked: bool, cue: u32, frequency: u32) -> CommonCue {
    CommonCue {
        source,
        banked,
        delivery: CommonCueDelivery::Queued,
        words: [cue, 8, frequency, 0x10000, 0],
    }
}

///43aa40's first less-than5000ms warning uses the actual active team's bank.
///The retained CueState owns the once-only latch, not the audio backend.
fn turn_warning(team: u32) -> CommonCue {
    queued(CommonCueSource::Team(team), true, 0x16, 0x10000)
}

///The subsequent changed-second call in43aa40 uses signed division toward
///zero. Only the admitted nonnegative less-than5000ms timer arm is supported.
fn countdown_second(remaining_ms: i32) -> Result<CommonCue, &'static str> {
    if !(0..5000).contains(&remaining_ms) {
        return Err("The controller countdown cue is outside its admitted timer arm.");
    }
    let frequency = (((remaining_ms + 999) / 1000) << 16) / -20 + 0x10000;
    Ok(queued(
        CommonCueSource::Environment,
        false,
        0x3d,
        frequency as u32,
    ))
}

///43aa40 emits this independently when a positive4d8 decrement reaches zero,
///BEFORE the warning/changed-second arm. A zero-to-zero visit does not emit it.
pub(super) fn countdown_expiry() -> CommonCue {
    queued(CommonCueSource::Environment, false, 0x3d, 0x10000)
}

///Only original4c0 and4d4 are retained. The caller supplies its existing actual
///post-advance countdown, before releasing the active owner. Receipt creation
///does not itself advance time or mutate the authoritative turn processor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct CueState {
    warned: bool,
    previous_seconds: i32,
    ///Controller534/538, written by the actual5c/3fd producers. This is
    ///deliberately distinct from the actor's later live position or camera.
    reply_origin: Option<w2_sim::ground_step::GroundPosition>,
    ///439c80/3fe writes48c into500/504/508/50c; only439400 clears them.
    tiers: [u32; 4],
    ///439c80/3f2 sets51c while48c is nonzero; only439400 clears it.
    drowning: bool,
    ///439400's520 FirstBlood latch, retained for the whole match.
    first_blood: bool,
}

///439400's committed inputs. The caller supplies its staged statistics and
///turn owners, the controller's4159d0 team words and the current journal.
pub(super) struct CommentaryContext<'a, 'session> {
    pub services: &'a mut w2_sim::worm_movement::MovementMatchServices<
        'session,
        { w2_sim::hotseat_match::MATCH_WORMS },
    >,
    pub journal: &'a mut super::request_journal::MatchRequestJournal,
    pub statistics: &'a mut crate::round_series::statistics::MatchStatistics,
    pub turn: &'a mut w2_sim::hotseat_match::TurnState,
    pub team_health: [i32; w2_sim::hotseat_match::MAX_TEAMS],
    pub counts: &'a [u8],
}

impl CueState {
    ///438fd0 clears4c0, but does not assign4d4 at normal turn start.
    pub(super) fn begin_turn(&mut self) {
        self.warned = false;
    }

    pub(super) fn observe_countdown(
        &mut self,
        active_team: u32,
        remaining_ms: i32,
    ) -> Result<Option<CommonCue>, &'static str> {
        if active_team == 0 || remaining_ms >= 5000 {
            return Ok(None);
        }
        if active_team > w2_sim::hotseat_match::MAX_TEAMS as u32 || remaining_ms < 0 {
            return Err("The controller countdown has no admitted active team/timer.");
        }
        let seconds = remaining_ms / 1000;
        let cue = if !self.warned {
            Some(turn_warning(active_team))
        } else if self.previous_seconds != seconds {
            Some(countdown_second(remaining_ms)?)
        } else {
            None
        };
        self.warned = true;
        self.previous_seconds = seconds;
        Ok(cue)
    }

    pub(super) fn record_origin(&mut self, position: w2_sim::ground_step::GroundPosition) {
        self.reply_origin = Some(position);
    }

    pub(super) fn canonical_words(&self) -> [u32; 11] {
        let (present, x, y) = self.reply_origin.map_or((0, 0, 0), |position| {
            (1, position.x as u32, position.y as u32)
        });
        [
            u32::from(self.warned),
            self.previous_seconds as u32,
            present,
            x,
            y,
            self.tiers[0],
            self.tiers[1],
            self.tiers[2],
            self.tiers[3],
            u32::from(self.drowning),
            u32::from(self.first_blood),
        ]
    }

    ///One tick's delivered3fe/3f2 notices, using the48c owner retained while
    ///they were sent. A zero owner ignores both, exactly like439c80.
    pub(super) fn observe_notices(
        &mut self,
        owner_team: Option<u32>,
        tiers: super::request_journal::BlastTiers,
        drowning: bool,
    ) {
        let Some(team) = owner_team.filter(|&team| team != 0) else {
            return;
        };
        for (index, field) in self.tiers.iter_mut().enumerate() {
            if tiers.0 & (1 << index) != 0 {
                *field = team;
            }
        }
        if drowning {
            self.drowning = true;
        }
    }

    ///Exact439400. Returns its nonzero result, which only43aa40's settled
    ///caller consumes; the4276a0/41f caller ignores it. Every branch clears
    ///4f4..528 except the4b8/48c/494 words and the520 latch.
    pub(super) fn commentary(&mut self, ctx: CommentaryContext<'_, '_>) -> Result<bool, String> {
        let owner = ctx.statistics.attribution_owner();
        let damage = ctx.statistics.turn_damage();
        let pending = ctx.turn.attack_commentary;
        if let Some(owner) = owner
            && pending
        {
            ctx.statistics.record_attack_turn(owner)?;
        }
        let health = ctx.team_health;
        let alive = |team: u32| -> Result<bool, String> {
            team.checked_sub(1)
                .and_then(|index| health.get(index as usize))
                .map(|&value| value != 0)
                .ok_or_else(|| "The commentary team has no4159d0 word.".to_owned())
        };
        let origin = ctx.journal.controller_position;
        let reply = |team: u32,
                     journal: &super::request_journal::MatchRequestJournal,
                     services: &w2_sim::worm_movement::MovementMatchServices<
            '_,
            { w2_sim::hotseat_match::MATCH_WORMS },
        >| {
            let origin =
                origin.ok_or("The commentary reply has no retained controller position.")?;
            controller_reply_team(team, origin, &journal.common_registry, services.actors())
        };
        let last_started = u32::from(ctx.turn.previous_team());
        let mut cue = None;
        let consumed = if !self.first_blood && damage.damage != 0 && last_started != 0 {
            self.first_blood = true;
            cue = Some((last_started, 0x10));
            true
        } else if damage.self_team != 0 {
            let team = damage.self_team;
            let other = reply(team, ctx.journal, ctx.services)?;
            if alive(team)? && ctx.turn.attacked {
                cue = Some(match (draw(ctx.services)? >> 16) % 3 {
                    0 => (other, 0x2f),
                    1 => (other, 0x22),
                    _ => (team, 4),
                });
            }
            true
        } else if damage.traitor_team != 0 && alive(damage.traitor_team)? {
            cue = Some((damage.traitor_team, 0x31));
            true
        } else if let Some((team, bank)) = self
            .tiers
            .iter()
            .zip([0x2c, 1, 0xc, 3])
            .find(|(team, _)| **team != 0)
            .map(|(team, bank)| (*team, bank))
        {
            cue = Some((team, bank));
            true
        } else if damage.revenge_team != 0 && alive(damage.revenge_team)? {
            cue = Some((damage.revenge_team, 0x2d));
            true
        } else if let Some([team, _]) = owner.filter(|_| self.drowning) {
            cue = Some((team, 0xd));
            true
        } else if damage.damage != 0 {
            if damage.greatest_team != 0 && alive(damage.greatest_team)? {
                let bank = match (draw(ctx.services)? >> 16) % 3 {
                    0 => 0x17,
                    1 => 0x1b,
                    _ => 0x38,
                };
                cue = Some((damage.greatest_team, bank));
                true
            } else {
                false
            }
        } else if !pending || last_started == 0 {
            false
        } else {
            let other = reply(last_started, ctx.journal, ctx.services)?;
            cue = Some(if draw(ctx.services)? & 0x10000 == 0 {
                (last_started, 0x29)
            } else {
                (other, 0x1f)
            });
            true
        };
        self.tiers = [0; 4];
        self.drowning = false;
        ctx.turn.attack_commentary = false;
        ctx.statistics.clear_turn_damage();
        if let Some((team, bank)) = cue {
            ctx.journal
                .retain_common_cue(
                    queued(CommonCueSource::Team(team), true, bank, 0x10000),
                    ctx.counts,
                )
                .string_err()?;
        }
        Ok(consumed)
    }

    ///43ac92 supplies the active team and retained534/538. Only category9
    ///entries in the SAME current physical traversal participate. No health,
    ///nearest-team, drawing-rank or RNG substitution is made.
    pub(super) fn timeout_cue(
        &self,
        active_team: u32,
        registry: &super::common_registry::CommonRegistry,
        actors: &[Option<w2_sim::worm_movement::PreparedControl>;
             w2_sim::hotseat_match::MATCH_WORMS],
    ) -> Result<CommonCue, String> {
        if !(1..=w2_sim::hotseat_match::MAX_TEAMS as u32).contains(&active_team) {
            return Err("The timeout reply has no admitted active team.".to_owned());
        }
        let origin = self
            .reply_origin
            .ok_or("The timeout reply has no retained controller position.")?;
        reply_cue(active_team, origin, registry, actors, 2)
    }

    pub(super) fn reply_origin(&self) -> Option<w2_sim::ground_step::GroundPosition> {
        self.reply_origin
    }
}

///439fd9..439fea passes packet team, retained534x and538y after40a.
///The caller supplies that same committed position and physical traversal;
///neither the later live actor pose nor a guessed next team can replace it.
pub(super) fn surrender_cue(
    team: u32,
    origin: w2_sim::ground_step::GroundPosition,
    registry: &super::common_registry::CommonRegistry,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; w2_sim::hotseat_match::MATCH_WORMS],
) -> Result<CommonCue, String> {
    if !(1..=w2_sim::hotseat_match::MAX_TEAMS as u32).contains(&team) {
        return Err("The surrender reply has no admitted team.".to_owned());
    }
    reply_cue(team, origin, registry, actors, 9)
}

///Shared409/439400 reply: the same admitted team and45d0d0 traversal.
pub(super) fn controller_reply_cue(
    team: u32,
    origin: w2_sim::ground_step::GroundPosition,
    registry: &super::common_registry::CommonRegistry,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; w2_sim::hotseat_match::MATCH_WORMS],
    bank: u32,
) -> Result<CommonCue, String> {
    if !(1..=w2_sim::hotseat_match::MAX_TEAMS as u32).contains(&team) {
        return Err("The controller reply has no admitted team.".to_owned());
    }
    reply_cue(team, origin, registry, actors, bank)
}

///439400's two45ca70 calls draw the authoritative1138 stream.
fn draw(
    services: &mut w2_sim::worm_movement::MovementMatchServices<
        '_,
        { w2_sim::hotseat_match::MATCH_WORMS },
    >,
) -> Result<u32, String> {
    services.with_random(|random| {
        Ok::<_, String>(random.next_u32(w2_sim::random::GameRandomStream::State1138))
    })
}

fn controller_reply_team(
    team: u32,
    origin: w2_sim::ground_step::GroundPosition,
    registry: &super::common_registry::CommonRegistry,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; w2_sim::hotseat_match::MATCH_WORMS],
) -> Result<u32, String> {
    if !(1..=w2_sim::hotseat_match::MAX_TEAMS as u32).contains(&team) {
        return Err("The controller reply has no admitted team.".to_owned());
    }
    physical_reply_team(team, origin, registry, actors)
}

fn reply_cue(
    excluded: u32,
    origin: w2_sim::ground_step::GroundPosition,
    registry: &super::common_registry::CommonRegistry,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; w2_sim::hotseat_match::MATCH_WORMS],
    bank: u32,
) -> Result<CommonCue, String> {
    let team = physical_reply_team(excluded, origin, registry, actors)?;
    Ok(queued(CommonCueSource::Team(team), true, bank, 0x10000))
}

fn physical_reply_team(
    excluded: u32,
    origin: w2_sim::ground_step::GroundPosition,
    registry: &super::common_registry::CommonRegistry,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; w2_sim::hotseat_match::MATCH_WORMS],
) -> Result<u32, String> {
    let mut candidates = Vec::new();
    for entry in registry.physical_entries() {
        let super::common_registry::RegistryEntity::Actor { slot } = entry.entity else {
            continue;
        };
        let actor = actors
            .get(usize::from(slot))
            .and_then(Option::as_ref)
            .ok_or("The controller reply physical actor is absent.")?;
        let landing = actor.words().body.contact.landing;
        if landing.entry.word_78 == 9 {
            candidates.push((landing.entry.word_134, landing.position));
        }
    }
    Ok(reply_team(excluded, origin, candidates))
}

///437a80(bank, radius), called by437cc0 after its late-fuse1138 selector.
///The first strictly nearest category9/10 body of the physical traversal, by
///`|(projectile-body)>>16|` per axis, answers7d3; its team speaks the bank
///queued3/unity/unity/0. Selector3 (Grenade13) is unreachable after `%3`.
pub(super) fn late_fuse_warning(
    selector: u8,
    projectile: w2_sim::ground_step::GroundPosition,
    radius: i32,
    registry: &super::common_registry::CommonRegistry,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; w2_sim::hotseat_match::MATCH_WORMS],
) -> Result<Option<CommonCue>, String> {
    let bank = *[0x2e, 0x30, 0x35]
        .get(usize::from(selector))
        .ok_or("The late-fuse warning selector is outside437cc0's three cases.")?;
    let mut nearest: Option<(u32, i32)> = None;
    for entry in registry.physical_entries() {
        let super::common_registry::RegistryEntity::Actor { slot } = entry.entity else {
            continue;
        };
        //A registry entry without a body cannot answer7d3.
        let Some(actor) = actors.get(usize::from(slot)).and_then(Option::as_ref) else {
            continue;
        };
        let landing = actor.words().body.contact.landing;
        if !matches!(landing.entry.word_78 & 0x1f, 9 | 10) {
            continue;
        }
        let axis = |from: i32, to: i32| (from.wrapping_sub(to) >> 16).wrapping_abs();
        let distance = axis(projectile.x, landing.position.x)
            .wrapping_add(axis(projectile.y, landing.position.y));
        if radius < distance || nearest.is_some_and(|(_, best)| distance >= best) {
            continue;
        }
        nearest = Some((landing.entry.word_134, distance));
    }
    Ok(nearest.map(|(team, _)| CommonCue {
        source: CommonCueSource::Team(team),
        banked: true,
        delivery: CommonCueDelivery::Queued,
        words: [bank, 3, 0x10000, 0x10000, 0],
    }))
}

///45d0d0 chooses the LAST greatest signed wrapping Manhattan distance among
///other teams. The first eligible entry wins even if its distance overflows;
///equal later distances replace it. No eligible entry returns the caller team.
fn reply_team(
    excluded: u32,
    origin: w2_sim::ground_step::GroundPosition,
    candidates: impl IntoIterator<Item = (u32, w2_sim::ground_step::GroundPosition)>,
) -> u32 {
    let mut selected = 0;
    let mut greatest = 0;
    for (team, position) in candidates {
        if team == excluded {
            continue;
        }
        let distance = origin
            .x
            .wrapping_sub(position.x)
            .wrapping_abs()
            .wrapping_add(origin.y.wrapping_sub(position.y).wrapping_abs());
        if selected == 0 || distance >= greatest {
            selected = team;
            greatest = distance;
        }
    }
    if selected == 0 { excluded } else { selected }
}

///The caller supplies the checked415a10 aggregate from the SAME persistent
///statistics owner. Every nonzero full word, including negative, selects33.
pub(super) fn terminal_cue(team: u32, received: i32) -> CommonCue {
    queued(
        CommonCueSource::Team(team),
        true,
        if received == 0 { 0x11 } else { 0x33 },
        0x10000,
    )
}

///438fd0 saves active484 into494 at actual turn start.43aa40's draw branch
///uses this retained494 directly; unlike timeout/409/40a it calls no45d0d0.
pub(super) fn draw_cue(last_started_team: u32) -> Option<CommonCue> {
    (last_started_team != 0)
        .then(|| queued(CommonCueSource::Team(last_started_team), true, 2, 0x10000))
}

///42cde0 stores a primary loop at descriptor +c4 for four physicals. 435b40
///copies the record to the body, and 436210 starts its +334 word through
///45bf60 at kind4 when it is nonzero. Child (secondary) records carry none.
pub(super) const fn primary_loop(physical: u32, secondary: bool) -> Option<u32> {
    if secondary {
        return None;
    }
    match physical {
        17 => Some(0x10022), // Dynamite: Fuse
        35 => Some(0x1001d), // Salvation Army
        42 => Some(0x10021), // Old Woman
        48 => Some(0x1001e), // Magic Bullet
        _ => None,
    }
}

///435c92..cad queues a nonzero constructor cue at priority5 on the new body
///(only the Homing Pigeon's PigeonCoo13), then the primary loop starts.
///The loop is presentation-only; the caller keeps it out of canonical state.
pub(super) fn constructor_sounds(
    journal: &mut super::request_journal::MatchRequestJournal,
    slot: usize,
    order: u64,
    physical: u32,
    packet: [u32; 11],
) -> Result<Option<u32>, String> {
    let owner = [packet[0], packet[1]];
    let primary = packet[8] == 0;
    if physical == 4 && primary {
        journal
            .retain_queued_entity_effect(
                super::projectile_key(slot),
                order,
                owner,
                [0x13, 5, 0x10000, 0x10000, 0],
            )
            .string_err()?;
    }
    let cue = primary_loop(physical, !primary);
    if let Some(cue) = cue {
        journal
            .retain_entity_effect(
                super::projectile_key(slot),
                order,
                owner,
                [cue, 4, 0x10000, 0x10000, 0],
            )
            .string_err()?;
    }
    Ok(cue)
}
