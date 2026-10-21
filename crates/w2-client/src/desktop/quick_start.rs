//! First-match defaults use the same retained setup and normal match factory.

use super::*;
use w2_formats::weapon_dispatch::frontend_inventory_slot;
use w2_formats::weapon_scheme::{OwnedWeaponScheme, WeaponRowId, WeaponWordId};

mod ordinary;
use crate::StringErr;
use ordinary::Preset;

#[derive(Default)]
pub(super) struct QuickStart {
    pub enabled: bool,
    pub requested_teams: Option<super::team_editor::ai_games::QuickTeams>,
    initialized: bool,
    pending_weapons: bool,
    preset: Preset,
    message: String,
}

/// Preserve the supplied weapon mechanics, choosing only the two baseline
/// weapons for the starter loadout. Other schemes remain explicitly selectable.
fn starter_weapons(bytes: &[u8]) -> Result<OwnedWeaponScheme, String> {
    let mut scheme = OwnedWeaponScheme::parse(bytes).string_err()?;
    let stock = WeaponWordId::new(0).expect("stock word");
    let delay = WeaponWordId::new(1).expect("delay word");
    for row in WeaponRowId::iter() {
        let available = matches!(frontend_inventory_slot(row), 1 | 5);
        scheme.set_word(row, stock, if available { 10 } else { 0 });
        if available {
            scheme.set_word(row, delay, 0);
        }
    }
    Ok(scheme)
}

impl DesktopShell {
    pub(in crate::desktop) fn maintain_quick_start(&mut self) {
        if self.quick_start.pending_weapons && !self.worker.busy() {
            self.quick_start.pending_weapons = false;
            self.quick_start.message =
                format!("Default weapons could not be loaded. {}", self.data_message);
        }
        if !self.quick_start.initialized && !self.worker.busy() {
            let result = self.prepare_quick_start(false);
            if let Err(error) = result {
                self.quick_start.message = error;
            }
        }
    }

    pub(super) fn quick_start_setup(&mut self, ui: &mut ui::Ui) {
        self.maintain_quick_start();
        if self.quick_start.pending_weapons {
            ui.label("Preparing default weapons…");
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        } else if !self.quick_start.message.is_empty() {
            ui.add(ui::Label::new(&self.quick_start.message).wrap());
        }
        if self.shell.imported_options().is_some() && self.shell.imported_weapons().is_some() {
            ui.label("Ready to customize or play. A blank seed starts a new random match.");
        }
        if self
            .shell
            .imported_options()
            .and_then(|options| options.validated().ok())
            .and_then(|rules| rules.effective_value(22))
            == Some(1)
        {
            ui.label("Stockpiling retains round supplies between rounds.");
        }
        if ui
            .add_enabled(
                !self.worker.busy(),
                ui::Button::new("Use ordinary defaults"),
            )
            .clicked()
        {
            self.quick_start.preset = Preset::Ordinary;
            self.quick_start.message = self.prepare_quick_start(true).err().unwrap_or_default();
            self.hotseat.message.clear();
        }
        if ui
            .add_enabled(!self.worker.busy(), ui::Button::new("Use preview preset"))
            .clicked()
        {
            self.quick_start.preset = Preset::Preview;
            self.quick_start.message = self.prepare_quick_start(true).err().unwrap_or_default();
            self.hotseat.message.clear();
        }
    }

    fn prepare_quick_start(&mut self, reset: bool) -> Result<(), String> {
        // Wait for first-run library loading before supplying temporary teams
        // for an empty or incomplete saved library. Original/user files stay intact.
        if self.quick_start.requested_teams.is_none() && self.shell.app().draft().teams.is_empty() {
            let teams = crate::team_library::TeamLibrary::starter_teams();
            self.shell.import_teams(
                crate::team_import::TeamImport::from_bytes(&teams.pool_bytes())?,
                [0, 1, -1, -1, -1, -1],
            )?;
            self.team_choices = [0, 1, -1, -1, -1, -1];
        }
        if reset || self.shell.imported_options().is_none() {
            self.shell
                .import_options(self.quick_start.preset.options()?)?;
            self.options_summary = self.quick_start.preset.options_summary().to_owned();
        }
        if reset {
            self.hotseat_options.worms_per_team = [4, 4, 0, 0, 0, 0];
            self.hotseat_options.first_team = self.quick_start.preset.first_team();
            self.hotseat_options.fuse_seconds = 3;
        }
        if reset || self.shell.imported_weapons().is_none() {
            let source = self.source.as_ref().ok_or(
                "Choose your game-data folder in Settings; the default match will then be prepared automatically."
            )?;
            self.worker
                .weapons(Arc::clone(source), "Weapons/Worms.wep".to_owned())?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.quick_start.pending_weapons = true;
            self.quick_start.message.clear();
        }
        self.quick_start.initialized = true;
        Ok(())
    }

    /// Hosting shares the local Setup, which the Setup screen prepares. When
    /// it still lacks teams or schemes, prepare Setup's defaults on a copy
    /// of the shell that passes through Setup and back, then keep the copy.
    pub(in crate::desktop) fn prepare_setup_for_hosting(&mut self) -> Result<(), String> {
        let shell = &self.shell;
        if !shell.app().draft().teams.is_empty()
            && shell.imported_options().is_some()
            && shell.imported_weapons().is_some()
        {
            return Ok(());
        }
        let source = Arc::clone(
            self.source
                .as_ref()
                .ok_or("Choose the game data folder before hosting.")?,
        );
        let mut staged = self.shell.clone();
        staged.back().string_err()?;
        staged.enter(Destination::Play).string_err()?;
        staged.hotseat().string_err()?;
        let mut choices = None;
        if staged.app().draft().teams.is_empty() {
            let teams = crate::team_library::TeamLibrary::starter_teams();
            let selected = [0, 1, -1, -1, -1, -1];
            staged.import_teams(
                crate::team_import::TeamImport::from_bytes(&teams.pool_bytes())?,
                selected,
            )?;
            choices = Some(selected);
        }
        if staged.imported_options().is_none() {
            staged.import_options(self.quick_start.preset.options()?)?;
        }
        let mut editor = None;
        if staged.imported_weapons().is_none() {
            let data =
                w2_assets::AssetSource::read(source.as_ref(), "Weapons/Worms.wep").string_err()?;
            let loaded = WeaponEditor::from_bytes(&data.bytes)
                .map_err(|_| "The default weapon scheme could not be loaded.".to_owned())?;
            let scheme = self.quick_start.preset.weapons(loaded.bytes())?;
            staged.import_weapons(scheme.raw_bytes())?;
            editor = WeaponEditor::from_bytes(scheme.raw_bytes()).ok();
        }
        staged.back().string_err()?;
        staged.back().string_err()?;
        staged.enter(Destination::Multiplayer).string_err()?;
        self.shell = staged;
        if let Some(choices) = choices {
            self.team_choices = choices;
        }
        if let Some(editor) = editor {
            self.weapon_editor = Some(Box::new(editor));
            self.weapon_summary = self.quick_start.preset.weapons_summary().to_owned();
        }
        Ok(())
    }

    pub(super) fn accept_quick_start_weapons(&mut self, editor: &WeaponEditor) -> bool {
        if !self.quick_start.pending_weapons {
            return false;
        }
        self.quick_start.pending_weapons = false;
        if self.shell.view() != View::Setup {
            self.quick_start.initialized = false;
            return true;
        }
        let result = self
            .quick_start
            .preset
            .weapons(editor.bytes())
            .and_then(|scheme| self.shell.import_weapons(scheme.raw_bytes()));
        match result {
            Ok(()) => {
                self.weapon_editor = self.shell.imported_weapons().map(|scheme| {
                    Box::new(
                        WeaponEditor::from_bytes(scheme.raw_bytes())
                            .expect("checked starter scheme"),
                    )
                });
                self.weapon_summary = self.quick_start.preset.weapons_summary().to_owned();
                self.quick_start.message = self.quick_start.preset.ready_message().to_owned();
                self.hotseat.message.clear();
            }
            Err(error) => self.quick_start.message = error,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Create a Game works before local Setup has been opened: hosting
    /// prepares Setup's defaults on the way and stays on Multiplayer.
    #[test]
    fn hosting_prepares_setup_defaults_without_leaving_multiplayer() {
        let data = crate::test_support::TestDirectory::with_files(
            "w2-host-setup",
            &crate::hotseat_match::synthetic_hotseat_files(),
        );
        let mut desktop = DesktopShell::with_preferences(None, Ok(None));
        desktop.source = Some(Arc::new(w2_assets::NativeDirectory::open(&data).unwrap()));
        desktop.shell.enter(Destination::Multiplayer).unwrap();
        desktop.prepare_setup_for_hosting().unwrap();
        assert_eq!(desktop.shell.view(), View::Multiplayer);
        assert_eq!(desktop.shell.app().draft().teams.len(), 2);
        assert!(desktop.shell.imported_options().is_some());
        assert!(desktop.shell.imported_weapons().is_some());
        // A prepared Setup is shared as it is.
        let draft = desktop.shell.app().draft().clone();
        desktop.prepare_setup_for_hosting().unwrap();
        assert_eq!(desktop.shell.app().draft(), &draft);
    }
}
