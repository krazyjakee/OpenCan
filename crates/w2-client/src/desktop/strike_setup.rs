//! Read-only Setup projection from the selected checked source and inventory.
use super::*;

impl DesktopShell {
    pub(super) fn strike_setup_availability(&self, ui: &mut ui::Ui) {
        let selected = AssetPath::parse(&self.scene_landscape_path).ok();
        let scene = self.scene.as_deref().filter(|scene| {
            scene.resource_identity().is_some()
                && selected
                    .as_ref()
                    .zip(self.scene_loaded_landscape.as_ref())
                    .is_some_and(|(selected, loaded)| selected.case_key() == loaded.case_key())
        });
        let Some(scene) = scene else {
            ui.add(ui::Label::new("Strike availability: load the selected terrain preview to check this landscape.").wrap());
            return;
        };
        let Some(settings) = self
            .shell
            .weapon_configuration()
            .and_then(|value| value.settings().ok())
        else {
            ui.add(
                ui::Label::new(
                    "Strike availability: import a weapon scheme to check available strikes.",
                )
                .wrap(),
            );
            return;
        };
        let effects = self.shell.setup_effects(false).ok().flatten();
        let selectors = self.shell.team_selectors();
        let selected_slots: Vec<_> = selectors
            .into_iter()
            .filter_map(|slot| usize::try_from(slot).ok())
            .filter(|&slot| slot < 6)
            .collect();
        ui.push_id("setup-strike-availability", |ui| {
            ui.label("Strike availability");
            for id in w2_sim::air_strikes::StrikeId::ALL {
                let raw = id.physical();
                let name = w2_formats::game_weapon_dispatch::GameWeaponId::new(raw)
                    .ok()
                    .and_then(|id| id.metadata().short_label)
                    .unwrap_or("Strike");
                let admitted = crate::hotseat_match::strike_environment_availability(
                    settings,
                    raw,
                    scene.terrain().opaque_scalar(),
                );
                let status = match admitted {
                    Ok(false) => "unavailable on this landscape",
                    Err(_) => "unsupported selected settings",
                    Ok(true) => match effects.as_ref().filter(|_| !selected_slots.is_empty()) {
                        None => "stock not prepared",
                        Some(effects) => {
                            if selected_slots
                                .iter()
                                .any(|&slot| effects.effects.inventories()[slot][raw as usize] != 0)
                            {
                                "available"
                            } else {
                                "no stock"
                            }
                        }
                    },
                };
                ui.add(ui::Label::new(format!("{name}: {status}")).wrap());
            }
        });
    }
}
