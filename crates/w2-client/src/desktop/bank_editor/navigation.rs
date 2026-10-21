use super::*;

enum Choice {
    Save,
    Discard,
    Continue,
}
impl DesktopShell {
    pub(super) fn show_bank_overwrite_prompt(&mut self, ctx: &ui::Context) {
        let Some((source, target)) = self.bank_panel.overwrite_target else {
            return;
        };
        let name = self
            .bank_panel
            .editor
            .library()
            .bank(target)
            .map(|b| b.name().to_owned())
            .unwrap_or_default();
        let choice=ui::Modal::new(ui::Id::new("bank-copy-overwrite")).show(ctx,|ui| {
            super::super::frontend_ui::controls::classic_style(ui);
            ui.set_max_width((ctx.content_rect().width()-48.0).clamp(140.0,420.0));
            ui.heading(format!("Replace bank {name}?"));
            ui.label("Copy the current submitted bank edits over this bank. Its team assignments keep their identity. Undo remains available until saving.");
            ui.horizontal_wrapped(|ui| {
                let replace=bank_button(ui,"Replace named bank");let keep=bank_button(ui,"Keep existing bank");
                if self.bank_panel.back_prompt_fresh||ctx.memory(|m|m.focused().is_none()){keep.request_focus();}
                if replace.clicked(){Some(true)}else if keep.clicked(){Some(false)}else{None}
            }).inner
        }).inner;
        self.bank_panel.back_prompt_fresh = false;
        if let Some(replace) = choice {
            self.bank_panel.overwrite_target = None;
            self.bank_panel.restore_bank_focus = true;
            if replace {
                match self.confirm_original_bank_copy_over(source, target) {
                    Ok(()) => {
                        self.bank_panel.select(Some(target), self.bank_panel.phrase);
                        self.bank_panel.message="Bank copied with its target assignment identity retained. Save the library to commit it.".to_owned();
                    }
                    Err(e) => self.bank_panel.message = e,
                }
            } else if let Some(id) = self.bank_panel.last_focus {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
    }
    pub(super) fn show_bank_back_prompt(&mut self, ctx: &ui::Context) {
        if !self.bank_panel.back_prompt {
            return;
        }
        let fresh = self.bank_panel.back_prompt_fresh;
        let choice = ui::Modal::new(ui::Id::new("bank-unsaved-return"))
            .show(ctx, |ui| {
                super::super::frontend_ui::controls::classic_style(ui);
                ui.set_max_width((ctx.content_rect().width() - 48.0).clamp(140.0, 420.0));
                ui.heading("Unsaved sound bank changes");
                ui.label("Save changes, discard them, or keep editing.");
                ui.horizontal_wrapped(|ui| {
                    let save = bank_enabled(ui, !self.worker.busy(), "Save banks and return");
                    let discard = bank_button(ui, "Discard bank changes and return");
                    let keep = bank_button(ui, "Continue bank editing");
                    if fresh || ctx.memory(|m| m.focused().is_none()) {
                        keep.request_focus();
                    }
                    if save.clicked() {
                        Some(Choice::Save)
                    } else if discard.clicked() {
                        Some(Choice::Discard)
                    } else if keep.clicked() {
                        Some(Choice::Continue)
                    } else {
                        None
                    }
                })
                .inner
            })
            .inner;
        self.bank_panel.back_prompt_fresh = false;
        match choice {
            Some(Choice::Save) => {
                self.bank_panel.back_prompt = false;
                self.save_bank_library();
                if matches!(self.bank_panel.pending, Some(Operation::Save(_))) {
                    self.bank_panel.back_after_save = true;
                }
            }
            Some(Choice::Discard) => {
                self.bank_panel.back_prompt = false;
                self.bank_panel.editor.cancel();
                self.bank_panel
                    .select(self.bank_panel.selected, self.bank_panel.phrase);
                self.back();
            }
            Some(Choice::Continue) => {
                self.bank_panel.back_prompt = false;
                self.bank_panel.pending_assignment = None;
                if let Some(id) = self.bank_panel.last_focus {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            }
            None => {}
        }
    }
    pub(super) fn complete_pending_bank_assignment(&mut self) -> bool {
        let Some(name) = self.bank_panel.pending_assignment.take() else {
            return true;
        };
        let validation = self.validate_bank_assignment(&name);
        match self.assign_team_bank_choice(&name, move |_| validation) {
            Ok(()) => {
                self.bank_panel.picker_choice = name;
                true
            }
            Err(e) => {
                self.bank_panel.message = e;
                false
            }
        }
    }
}
