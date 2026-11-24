//! Borrowed normal MatchCore firearm adapter. Every ray uses the existing
//! staged movement/health/RNG and the terrain written by preceding rays.

use super::{
    MatchBlast, MatchControls, PreparedMatchResources, TurnState, direct_contact,
    terrain_changes::LazyStagedTerrain,
};
use crate::StringErr;
use w2_sim::firearms::{
    FirearmCandidate, FirearmControl, FirearmImpact, FirearmMiss, FirearmPhase, FirearmProfile,
    FirearmShot, FirearmSound, FirearmWorld,
};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::random::GameRandomStream;
use w2_sim::worm_movement::MovementMatchServices;

pub(super) struct World<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a super::CheckedHotseatSetup,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub effects: super::fire_host::CommonEffects<'a>,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub terrain: LazyStagedTerrain,
    pub journal: &'a mut super::request_journal::MatchRequestJournal,
    pub blasts: &'a mut super::terrain_changes::TerrainChanges,
    ///The same live registry used by placed physics/events and blast chains.
    pub projectiles: &'a mut super::ProjectilePool,
}

impl FirearmWorld for World<'_, '_> {
    type Error = String;
    fn draw(&mut self, stream: GameRandomStream) -> u32 {
        self.services
            .with_random(|random| Ok::<_, core::convert::Infallible>(random.next_u32(stream)))
            .expect("infallible random draw")
    }
    fn varied_damage(&mut self, base: i32, percent: i32) -> i32 {
        self.services
            .with_random(|random| {
                Ok::<_, core::convert::Infallible>(random.percentage_variation(base, percent))
            })
            .expect("infallible variation")
    }
    fn candidate_count(&self) -> usize {
        self.projectiles.key_count()
    }
    fn candidate(&self, index: usize) -> Option<FirearmCandidate> {
        if index >= MATCH_WORMS {
            //Graves and the terrain key are not firearm candidates.
            let super::EntityKey::Projectile(slot) = super::entity_key(index) else {
                return None;
            };
            let entry = self.projectiles.get(slot)?.as_ref()?;
            return ((entry.mine.is_some() || entry.world.is_some()) && !entry.body.removed)
                .then_some(FirearmCandidate {
                    physical_slot: index,
                    category: entry
                        .world
                        .map(|world| u32::from(world.category()))
                        .unwrap_or(13),
                    position: entry.body.position,
                });
        }
        let actor = self.services.actors().get(index)?.as_ref()?;
        let landing = actor.words().body.contact.landing;
        Some(FirearmCandidate {
            physical_slot: index,
            category: landing.entry.word_78,
            position: landing.position,
        })
    }
    fn terrain_solid(&mut self, x: i32, y: i32) -> Result<bool, String> {
        let mask = w2_sim::terrain::MonoMask::new(
            self.resources.terrain.mask().layout(),
            self.terrain.collision(self.resources),
        )
        .string_err()?;
        Ok(mask.get(x, y) != 0)
    }
    fn impact(&mut self, impact: FirearmImpact) -> Result<(), String> {
        //424bb0 sends terrain3fd to the terrain receiver, then4218c0 sends
        //direct426. It does not send another radial worm3fd on this path.
        self.effects.terrain_burst(
            super::fire_host::TerrainEffectInputs {
                services: self.services,
                resources: self.resources,
                configuration: self.configuration,
                controls: self.controls,
                turn: self.turn,
                projectiles: self.projectiles,
                graves: self.graves,
                changes: self.blasts,
                terrain: &mut self.terrain,
                journal: self.journal,
            },
            MatchBlast {
                position: impact.contact.position,
                power: impact.terrain_power,
                impulse_percent: impact.terrain_impulse_percent,
                percentage_notice: false,
            },
            impact.effect_word as i32,
        )?;
        for slot in 0..self.candidate_count() {
            let Some(candidate) = self.candidate(slot) else {
                continue;
            };
            //424bb0 passes direct=0:4218c0 includes source and moving
            //candidates. Only direct=1 melee paths consult virtualf0.
            let Some(damage) = w2_sim::firearms::area_damage(impact.contact, candidate) else {
                continue;
            };
            self.journal.flush(self.services).string_err()?;
            let hit = direct_contact::DirectHit {
                kind: w2_sim::firearms::FirearmContact::KIND,
                position: impact.contact.position,
                impulse: impact.contact.impulse,
                damage,
            };
            if slot < MATCH_WORMS {
                direct_contact::receive_with_registry(
                    slot,
                    hit,
                    self.services,
                    self.resources,
                    self.terrain.collision(self.resources),
                    self.controls,
                    self.turn,
                    Some(super::terrain_tools::ExitRegistry {
                        configuration: self.configuration,
                        projectiles: self.projectiles,
                        graves: self.graves,
                    }),
                    self.journal,
                )?;
            } else {
                let super::EntityKey::Projectile(slot) = super::entity_key(slot) else {
                    return Err("The contacted mine is no longer in the physical registry.".into());
                };
                let entry = self.projectiles[slot]
                    .as_mut()
                    .ok_or("The contacted mine is no longer in the physical registry.")?;
                super::placed_host::receive_contact(entry, hit)?;
            }
            self.journal.flush(self.services).string_err()?;
        }
        Ok(())
    }
    fn miss(&mut self, _miss: FirearmMiss) -> Result<(), String> {
        //The leaf already consumed endpoint and ring draws. Presentation has
        //no retained gameplay state and must not replay those draws.
        Ok(())
    }
}

impl World<'_, '_> {
    /// Run after the one real actor prefix, before the next physical actor.
    pub fn control(
        &mut self,
        slot: usize,
        profile: FirearmProfile,
        aim: i32,
    ) -> Result<bool, String> {
        let actor = *self.services.actor(slot).string_err()?;
        let words = actor.words();
        let mode = words.body.contact.landing.entry.word_8c;
        if !matches!(mode, 0x67..=0x6b) || actor.health().is_none_or(|h| h.current <= 0) {
            if !matches!(
                self.controls.firearms[slot].phase,
                FirearmPhase::Aiming | FirearmPhase::Retired
            ) {
                self.controls.finish_ammunition(slot);
                self.controls.firearms[slot].interrupt();
                self.controls.firearm_loop[slot] = false;
            }
            return Ok(false);
        }
        self.journal.flush(self.services).string_err()?;
        let active = self.turn.active.map(super::super::controls::physical_slot) == Some(slot)
            && self.turn.phase == w2_sim::hotseat_match::TurnPhase::Active;
        //420580 arms28c on Shotgun before-entry.420830 clears that latch
        //and emits31 BEFORE its first reload countdown decrement. The checked
        //action's unique Before/18c/20 entry represents that same first visit;
        //a rejected tick retains both counter and provisional request.
        if profile.id == w2_sim::firearms::FirearmId::Shotgun
            && self.controls.firearms[slot].phase == FirearmPhase::Before
            && words.provider.current.resource_8 == 0x18c
            && self.controls.firearms[slot].remaining == 20
        {
            self.services.emit_match_effect(slot, 0x31).string_err()?;
        }
        let control = self.controls.firearms[slot].control(
            profile,
            words.provider.current.resource_8,
            active,
        );
        match control {
            FirearmControl::Fire => {
                let action = self.controls.firearms[slot];
                let shot = FirearmShot::checked(
                    slot,
                    words.body.contact.landing.position,
                    aim,
                    words.body.contact.word_1a0 as i32,
                    action.shot,
                    action.shots,
                )
                .ok_or("The firearm shot is outside its checked domain.")?;
                super::firearms::fire(profile, shot, self, |world| {
                    super::inventory_actions::record_team_firing_sequence(
                        world.services,
                        world.turn,
                        world.resources,
                        Some(world.terrain.collision(world.resources)),
                        slot,
                        [action.actions_used, profile.actions],
                        crate::hotseat_match::configuration::descriptor_counts_attack(
                            profile.id as u32,
                        ),
                    )?;
                    world.turn.record_weapon_retirement(
                        profile.retreat_ms,
                        world.services.actors()[slot]
                            .as_ref()
                            .and_then(|actor| actor.health())
                            .is_some_and(|health| health.current > 0),
                    );
                    world.controls.ammo_pending[slot] = true;
                    let prelude = profile.id.prelude();
                    match prelude.sound {
                        FirearmSound::Loop(cue) if !world.controls.firearm_loop[slot] => {
                            world.services.emit_match_effect(slot, cue).string_err()?;
                            world.controls.firearm_loop[slot] = true;
                        }
                        FirearmSound::Effect(cue) => {
                            world.services.emit_match_effect(slot, cue).string_err()?
                        }
                        _ => {}
                    }
                    //423b70 puff Y then X; no physical shooter recoil.
                    let y_draw = world.draw(GameRandomStream::State113c);
                    let x_draw = world.draw(GameRandomStream::State113c);
                    let puff = prelude.puff_words(
                        words.body.contact.landing.position,
                        words.body.contact.word_1a0 as i32,
                        world.services.environment().force_y,
                        y_draw,
                        x_draw,
                    );
                    world
                        .journal
                        .append_common_sprite(
                            world.services,
                            &mut world.effects.state.common_sprites,
                            w2_sim::common_effects::CommonExplosion { words: puff },
                        )
                        .string_err()?;
                    Ok(())
                })?;
                let still_prefire = self
                    .services
                    .actor(slot)
                    .string_err()?
                    .words()
                    .body
                    .contact
                    .landing
                    .entry
                    .word_8c
                    == 0x69;
                self.controls.firearms[slot].shot_dispatched(profile, still_prefire);
                if still_prefire {
                    self.pose(slot, 0x6a, profile.after_resource(), aim)?;
                }
            }
            FirearmControl::Reloaded => self.pose(slot, 0x69, profile.aim_resource(), aim)?,
            FirearmControl::Before => self.pose(
                slot,
                0x69,
                if profile.id == w2_sim::firearms::FirearmId::Shotgun {
                    0x18c
                } else {
                    profile.aim_resource()
                },
                aim,
            )?,
            FirearmControl::Aiming => self.pose(slot, 0x67, profile.aim_resource(), aim)?,
            FirearmControl::Finishing => {
                //420d40: all four firearms are class1 with subtype!=2, so6b
                //entry replaces the fire sprite with4238f0's aim resource at
                //the current phase. 41fe40 later recovers it and plays its bak.
                let current = self
                    .services
                    .actor(slot)
                    .string_err()?
                    .words()
                    .provider
                    .current;
                if current.resource_8 == profile.aim_resource() {
                    self.services
                        .enter_match_pose(slot, 0x6b, false, &[])
                        .string_err()?;
                } else {
                    self.pose(slot, 0x6b, profile.aim_resource(), current.phase_c as i32)?;
                }
                //41d3c0 retains314 throughout6b; its first later65/67
                //prefix owns release, rather than this provider transition.
            }
            FirearmControl::Retired => {
                let actor = self.services.actor(slot).string_err()?;
                let (clear, poses) =
                    super::idle_pose::entry(actor, &self.controls.surrendered, self.resources)
                        .string_err()?;
                self.services
                    .enter_match_pose(slot, 0x65, clear, &poses)
                    .string_err()?;
                self.controls.finish_ammunition(slot);
                return Ok(true);
            }
            FirearmControl::None => {}
        }
        Ok(false)
    }

    fn pose(&mut self, slot: usize, mode: u32, resource: u32, aim: i32) -> Result<(), String> {
        let pose = self.resources.pose(resource, aim as u32)?;
        self.services
            .enter_match_pose(slot, mode, true, &[pose])
            .string_err()
    }
}
