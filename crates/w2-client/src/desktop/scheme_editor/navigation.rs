use super::*;

impl DesktopShell {
    pub(super) fn apply_weapon_changes(&mut self) {
        let Some(editor) = self.weapon_editor.as_ref() else {
            return;
        };
        let from_setup = self.shell.view() == View::Editor(EditorKind::Weapons);
        if from_setup {
            if let Err(error) = self.shell.apply_weapon_edits(editor.working().raw_bytes()) {
                self.data_message = error;
                return;
            }
        } else if self.shell.view() != View::LibraryFeature(EditorKind::Weapons) {
            return;
        }
        self.weapon_editor.as_mut().unwrap().apply();
        self.data_message = "Weapon changes applied for this run.".to_owned();
        if from_setup {
            self.weapon_back = None;
            self.weapon_restore_focus = None;
            self.weapon_editor_focus = None;
            self.folder_browser_open = false;
            self.worker.cancel();
            self.focus_scene = false;
            self.focus_editor = Some(EditorKind::Weapons);
        } else {
            self.back();
        }
    }

    pub(in crate::desktop) fn show_weapon_back_choice(&mut self, ctx: &ui::Context) {
        let Some(prompt) = self.weapon_back else {
            return;
        };
        let can_apply = !self.worker.busy();
        let mut focused_choice = false;
        let choice = ui::Modal::new(ui::Id::new("weapon-back-choice"))
            .show(ctx, |ui| {
                super::super::frontend_ui::controls::classic_style(ui);
                ui.set_max_width((ctx.content_rect().width() - 48.0).max(120.0));
                ui.heading("Unapplied weapon changes");
                ui.label("Apply changes for this run, discard them, or keep editing.");
                ui.horizontal_wrapped(|ui| {
                    let apply = ui.add_enabled(can_apply, ui::Button::new("Apply and return"));
                    let discard = ui.button("Discard and return");
                    let keep = ui.button("Continue editing");
                    if (prompt.focus_choice || ctx.memory(|memory| memory.focused().is_none()))
                        && keep.enabled()
                    {
                        keep.request_focus();
                        focused_choice = true;
                    }
                    if apply.clicked() {
                        Some(WeaponBackChoice::Apply)
                    } else if discard.clicked() {
                        Some(WeaponBackChoice::Discard)
                    } else if keep.clicked() {
                        Some(WeaponBackChoice::Continue)
                    } else {
                        None
                    }
                })
                .inner
            })
            .inner;
        // Escape and backdrop clicks leave the choice open. Only an explicit
        // choice commits navigation; repeated Escape cannot discard edits.
        if focused_choice && let Some(prompt) = &mut self.weapon_back {
            prompt.focus_choice = false;
        }
        match choice {
            Some(WeaponBackChoice::Apply) => {
                self.apply_weapon_changes();
            }
            Some(WeaponBackChoice::Discard) => self.back(),
            Some(WeaponBackChoice::Continue) => {
                self.weapon_back = None;
                self.weapon_restore_focus = prompt.focus.or(self.weapon_editor_focus);
                ctx.request_repaint();
            }
            None => {}
        }
    }
}
