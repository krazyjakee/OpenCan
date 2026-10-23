//! Class2 launch and herd continuation on the real actor's retained fields.
//! These methods run inside the existing normal actor visit/transaction.

use super::super::animal_actor::NormalAnimalActorContext;
use super::AnimalSettings;
use w2_sim::animal_weapons::{
    AnimalHerdEffect, AnimalHerdWords, AnimalLaunchAdmission, advance_animal_herd,
    animal_launch_admission, animal_launch_packet,
};

pub(in crate::hotseat_match::engine) struct NormalAnimalActor<'a> {
    pub settings: &'a AnimalSettings,
}

impl NormalAnimalActor<'_> {
    ///Call only after normal active actor/readiness/availability guards. Class2
    ///launches fixed power directly and consumes no class1 charging voice RNG.
    pub fn begin(&self, host: &mut NormalAnimalActorContext<'_, '_>) -> Result<(), String> {
        let launch = animal_launch_admission(
            self.settings.id,
            self.settings.launch_power_percent,
            host.selected_quantity(),
        )
        .ok_or("A strike carrier cannot use direct animal launch.")?;
        if launch.quantity < 1 {
            return Err("The selected animal quantity must be positive.".into());
        }
        //423490 increments258 for every admitted65..67 Fire before its class2
        //arm. Its424 pair (258,25c) then matches a one-action descriptor, so
        //439c80 neither ends nor later restores controls for a repeat Fire.
        let cells = &mut host.controls.animal_actor[host.slot];
        cells.uses_258 = cells.uses_258.wrapping_add(1);
        host.set_current_launch(launch);
        host.enter_before_launch()
    }

    ///424090 class2 branch, called at the existing launch boundary. No muzzle
    ///offset or launch randomization is added to the actor's actual pose.
    pub fn launch(&self, host: &mut NormalAnimalActorContext<'_, '_>) -> Result<(), String> {
        let mut input = host.launch_input();
        input.id = self.settings.id;
        let packet =
            animal_launch_packet(input).ok_or("A strike carrier has no class2 launch packet.")?;
        host.construct(packet)
    }

    ///420830 after the first424090/423b70 returns, before the existing6a
    ///transition. Only subkind1 takes this path; it uses actual298 again.
    pub fn after_initial_launch(&self, host: &mut NormalAnimalActorContext<'_, '_>) {
        let selected = host.selected_weapon();
        if selected != 0
            && matches!(
                self.settings.id,
                w2_sim::animal_weapons::AnimalId::MadCow
                    | w2_sim::animal_weapons::AnimalId::ClonedSheep
            )
        {
            host.retain_herd_weapon(selected);
            host.set_herd(AnimalHerdWords {
                total: host.selected_quantity(),
                next_ordinal: 2,
                delay_ms: 500,
            });
        }
    }

    ///425520 after the same actor's424330/421c90. Constructor callbacks may
    ///change or clear actor state: increment29c only after rereading it.
    pub fn advance_herd(&self, host: &mut NormalAnimalActorContext<'_, '_>) -> Result<(), String> {
        let step = advance_animal_herd(host.herd());
        host.set_herd(step.words);
        match step.effect {
            AnimalHerdEffect::None => Ok(()),
            AnimalHerdEffect::Finish => host.finish_herd(),
            AnimalHerdEffect::Launch { ordinal, total } => {
                host.set_current_launch(AnimalLaunchAdmission {
                    ordinal,
                    quantity: total,
                    //425520 rereads the current descriptor74 on repeats.
                    charge: self.settings.launch_power_percent.wrapping_shl(16) / 100,
                });
                self.launch(host)?;
                let mut words = host.herd();
                words.next_ordinal = words.next_ordinal.wrapping_add(1);
                host.set_herd(words);
                Ok(())
            }
        }
    }
}
