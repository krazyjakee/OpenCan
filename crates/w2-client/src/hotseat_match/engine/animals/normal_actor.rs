//! Class2 principal and herd suffix on the actual normal actor context.
//! ROOT has already run the one provider/common/health prefix. This adapter
//! never advances that prefix, collision physics, the shared suffix or a tick.

use super::super::animal_actor::NormalAnimalActorContext;
use super::NormalAnimalActor;
use crate::StringErr;
use w2_sim::animal_weapons::{AnimalHerdWords, animal_launch_packet};
use w2_sim::hotseat_match::ShotPhase;
use w2_sim::placed_explosives::{Class2DropWords, CurrentClass2DropHost, deploy_current_class2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct AnimalControlOutcome {
    pub finished: bool,
    pub continues_suffix: bool,
}
impl AnimalControlOutcome {
    const CONTINUING: Self = Self {
        finished: false,
        continues_suffix: true,
    };
}

///420a90 class2 entry: clear the provider, append87 at8000, then278=5.
fn enter_after(ctx: &mut NormalAnimalActorContext<'_, '_>) -> Result<(), String> {
    ctx.set_phase(ShotPhase::AfterLaunch, 0);
    let pose = ctx.pose(0x87, 0x8000)?;
    ctx.enter(0x6a, true, &[pose])?;
    ctx.set_phase(ShotPhase::AfterLaunch, 5);
    Ok(())
}

///420d40 class2 entry. Current supported normal setup admits one action;
///258==25c after its Fire. Only264!=268 therefore requests a provider restore.
///Keep the old provider phase and append only when its resource differs.
fn enter_finishing(ctx: &mut NormalAnimalActorContext<'_, '_>) -> Result<(), String> {
    let slot = ctx.slot;
    let cells = ctx.controls.animal_actor[slot];
    let current = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .provider
        .current;
    let mut poses = Vec::new();
    if cells.ordinal_264 != cells.total_268 {
        let resource =
            crate::hotseat_match::controls::animal_aim_resource(ctx.settings()?.id.physical_id())
                .ok_or("The class2 finishing provider is unavailable.")?;
        if current.resource_8 != resource {
            poses.push(ctx.pose(resource, current.phase_c)?);
        }
    }
    ctx.set_phase(ShotPhase::Finishing, ctx.counter());
    ctx.enter(0x6b, false, &poses)
}

///Actual41d3c0 class2 principal after the common prefix. Its return controls
///the caller's ONE shared suffix; it is not another action/turn scheduler.
pub(in crate::hotseat_match::engine) fn normal_actor_control(
    ctx: &mut NormalAnimalActorContext<'_, '_>,
) -> Result<AnimalControlOutcome, String> {
    let slot = ctx.slot;
    if ctx
        .services
        .actors()
        .get(slot)
        .and_then(Option::as_ref)
        .is_none()
    {
        return Ok(AnimalControlOutcome {
            finished: false,
            continues_suffix: false,
        });
    }
    let mode = ctx.mode()?;
    let expected = match ctx.controls.shooting[slot].phase {
        ShotPhase::BeforeLaunch => Some(0x69),
        ShotPhase::AfterLaunch => Some(0x6a),
        ShotPhase::Finishing => Some(0x6b),
        _ => None,
    };
    if expected.is_some_and(|expected| expected != mode) {
        //An earlier synchronous receiver already chose hit/death/idle. Finish
        //the pending common425 once without overwriting its selected mode.
        ctx.finish_herd()?;
        return Ok(AnimalControlOutcome {
            finished: true,
            continues_suffix: true,
        });
    }
    match mode {
        0x69 => {
            let old = ctx.counter();
            ctx.set_phase(ShotPhase::BeforeLaunch, old.wrapping_sub(1));
            if old == 0 {
                let settings = ctx.settings()?;
                NormalAnimalActor {
                    settings: &settings,
                }
                .launch(ctx)?;
                if ctx.services.actors()[slot].is_none() {
                    ctx.controls.finish_ammunition(slot);
                    ctx.controls.shooting[slot].interrupt();
                    ctx.controls.animal_actor[slot].selected_168 = 0;
                    return Ok(AnimalControlOutcome {
                        finished: true,
                        continues_suffix: false,
                    });
                }
                //420830 rereads168 and the current descriptor AFTER423b70.
                //A constructor which cleared selection cannot rearm the herd.
                if ctx.selected_weapon() != 0 {
                    let index = ctx.controls.selected_weapons[slot];
                    if let Some(current) = ctx.configuration.weapons[index].animal {
                        NormalAnimalActor { settings: &current }.after_initial_launch(ctx);
                    }
                }
                if ctx.mode()? == 0x69 {
                    enter_after(ctx)?;
                }
            }
        }
        0x6a => {
            let old = ctx.counter();
            ctx.set_phase(ShotPhase::AfterLaunch, old.wrapping_sub(1));
            if old == 0 {
                if ctx.herd().total != 0 {
                    //420c80 returns to65 while425520 retains the herd. Do
                    //not debit ammunition or report a finished action here.
                    ctx.set_phase(ShotPhase::Aiming, ctx.counter());
                    ctx.enter(0x65, false, &[])?;
                } else {
                    enter_finishing(ctx)?;
                }
            }
        }
        0x6b => {
            let cells = ctx.controls.animal_actor[slot];
            if cells.ordinal_264 < cells.total_268 {
                //Class2/mode2 initializes26c=0 in420580; its420df0
                //repeat gate expires immediately before the new69 entry.
                ctx.controls.animal_actor[slot].ordinal_264 = cells.ordinal_264.wrapping_add(1);
                ctx.enter_before_launch()?;
            } else {
                //The supported normal setup's one-action budget is exhausted.
                //The shared completion owns419480/425 and one ammo debit.
                ctx.enter(0x65, false, &[])?;
                ctx.finish_herd()?;
                return Ok(AnimalControlOutcome {
                    finished: true,
                    continues_suffix: true,
                });
            }
        }
        _ => {}
    }
    Ok(AnimalControlOutcome::CONTINUING)
}

///425520 AFTER the caller's shared424330/421c90 suffix. Read the actual2a0
///and current checked descriptor;2a8 remains the common retained selection
///binding. The owned producer constructs synchronously and rereads29c after
///callbacks. True reports a newly completed herd, never every idle visit.
pub(in crate::hotseat_match::engine) fn normal_actor_after_suffix(
    ctx: &mut NormalAnimalActorContext<'_, '_>,
) -> Result<bool, String> {
    if ctx
        .services
        .actors()
        .get(ctx.slot)
        .and_then(Option::as_ref)
        .is_none()
        || ctx.herd().total == 0
    {
        return Ok(false);
    }
    let settings = ctx.settings()?;
    NormalAnimalActor {
        settings: &settings,
    }
    .advance_herd(ctx)?;
    if ctx.services.actors()[ctx.slot].is_none() {
        return Ok(true);
    }
    if ctx.herd().total != 0 {
        return Ok(false);
    }
    //41a9a0 continues after this41d3c0 return: the65 entry made while the
    //herd was retained latched415ed0, and419480 cleared2a0 without another
    //entry. Release it now so43aa40 can start this425's retreat.
    ctx.services.release_match_roster(ctx.slot).string_err()?;
    Ok(true)
}

///Actual422d30's class2 arm for an airborne75/76/77/7b actor: 45bee0 stops the
///retained loop, then the SAME423190 kernel deploys at the current pose with
///no69 wind-up. Its herd gate and419480 run on this actual actor's words; a
///retained herd continues through `normal_actor_after_suffix`.
pub(in crate::hotseat_match::engine) fn normal_airborne_launch(
    ctx: &mut NormalAnimalActorContext<'_, '_>,
) -> Result<bool, String> {
    ctx.services.actor(ctx.slot).string_err()?;
    ctx.controls.firearm_loop[ctx.slot] = false;
    deploy_current_class2(&mut AirborneHost { ctx })
}

struct AirborneHost<'c, 'a, 'session> {
    ctx: &'c mut NormalAnimalActorContext<'a, 'session>,
}
impl AirborneHost<'_, '_, '_> {
    fn descriptor(&self) -> ([u32; 3], i32) {
        let index = self.ctx.controls.selected_weapons[self.ctx.slot];
        let weapon = self.ctx.configuration.weapons[index];
        (
            self.ctx.configuration.weapon_discriminators[weapon.id.index()],
            weapon.fixed_power_percent,
        )
    }
}
impl CurrentClass2DropHost for AirborneHost<'_, '_, '_> {
    type Error = String;
    fn words(&self) -> Result<Class2DropWords, String> {
        let slot = self.ctx.slot;
        self.ctx.services.actor(slot).string_err()?;
        let (descriptor, _) = self.descriptor();
        let cells = self.ctx.controls.animal_actor[slot];
        Ok(Class2DropWords {
            selected_168: cells.selected_168,
            input_260: cells.input_260,
            descriptor_64: descriptor[0],
            descriptor_68: descriptor[1],
            word_298: cells.quantity_298 as u32,
            aim_lock_23c: self.ctx.controls.rope[slot].word_23c as u32,
            charge_21c: self.ctx.controls.shooting[slot].charge,
            uses_258: cells.uses_258,
            word_264: cells.ordinal_264 as u32,
            word_268: cells.total_268 as u32,
        })
    }
    fn charge_parameters(&self) -> Result<(u32, i32), String> {
        let (descriptor, power) = self.descriptor();
        Ok((descriptor[2], power))
    }
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), String> {
        let slot = self.ctx.slot;
        self.ctx.services.actor(slot).string_err()?;
        self.ctx.controls.rope[slot].word_23c = words.aim_lock_23c as i32;
        self.ctx.controls.shooting[slot].charge = words.charge_21c;
        let cells = &mut self.ctx.controls.animal_actor[slot];
        cells.uses_258 = words.uses_258;
        cells.ordinal_264 = words.word_264 as i32;
        cells.total_268 = words.word_268 as i32;
        Ok(())
    }
    fn packet_424090(&self) -> Result<[u32; 11], String> {
        let mut input = self.ctx.launch_input();
        input.id = self.ctx.settings()?.id;
        animal_launch_packet(input)
            .ok_or_else(|| "A strike carrier has no class2 launch packet.".into())
    }
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), String> {
        self.ctx.construct(packet)
    }
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), String> {
        //Same420830 words:2a8=168,29c=2,2a4=500,2a0=298.
        self.ctx.retain_herd_weapon(selected);
        self.ctx.set_herd(AnimalHerdWords {
            total: count as i32,
            next_ordinal: 2,
            delay_ms: 500,
        });
        Ok(())
    }
    fn reset_419480(&mut self) -> Result<(), String> {
        self.ctx.finish_herd()
    }
}
