//! Review controls operate only on the installed runtime's presentation owner.
use super::DesktopShell;
use crate::action_replay::ReplayCommand;
use w2_ui as ui;

mod theme;

impl DesktopShell {
    ///Returns true while reviewing: the ordinary gameplay widgets and target
    ///surface must not be presented in the same frame.
    pub(super) fn action_replay_ui(&mut self, ui: &mut ui::Ui) -> bool {
        let Some(status) = self.action_replay_status() else {
            return false;
        };
        //Capture before any entry-frame history buttons allocate rows.
        let viewport = ui.available_rect_before_wrap();
        let shortcut = !ui.ctx().text_edit_focused()
            && ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::R));
        let immersive = self.game_input.immersive;
        if !status.viewing && immersive {
            if shortcut && status.manual_available {
                self.action_replay_command(ReplayCommand::Request);
            }
            return false;
        }
        if !status.viewing {
            self.ensure_saved_action_replays_loaded();
            //Original R requests this armed action, including while it is in
            //flight. It does not open an unrelated older completed turn.
            let request = ui.add_enabled(
                status.manual_available && !status.manual_pending,
                ui::Button::new(if status.manual_pending {
                    "Action replay requested"
                } else {
                    "Replay this action (R)"
                }),
            );
            if (request.clicked() || shortcut) && status.manual_available {
                self.action_replay_command(ReplayCommand::Request);
            }
            //Explicit modern history review is separate from original R.
            let open = ui.add_enabled(status.available, ui::Button::new("Review completed action"));
            if status.restore_focus {
                if status.available {
                    open.request_focus();
                    self.action_replay_command(ReplayCommand::FocusRestored);
                } else {
                    // Cancellation never joins its worker. Keep the focus
                    // request until this same bounded owner can reopen safely.
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(16));
                }
            }
            if open.clicked() && status.available {
                self.action_replay_command(ReplayCommand::View);
            }
            if status.available && ui.button("Save replay").clicked() {
                self.save_action_replay();
            }
            if !self.hotseat.saved_replays.is_empty() {
                let mut selected = self.hotseat.selected_saved_replay.clone();
                if !self
                    .hotseat
                    .saved_replays
                    .iter()
                    .any(|name| name == &selected)
                {
                    selected = self.hotseat.saved_replays[0].clone();
                }
                let mut load_clicked = false;
                ui.horizontal_wrapped(|ui| {
                    ui::ComboBox::from_id_salt("saved-action-replays")
                        .selected_text(&selected)
                        .show_ui(ui, |ui| {
                            for name in &self.hotseat.saved_replays {
                                ui.selectable_value(&mut selected, name.clone(), name);
                            }
                        });
                    if ui.button("Load replay").clicked() {
                        load_clicked = true;
                    }
                });
                self.hotseat.selected_saved_replay = selected.clone();
                if load_clicked {
                    self.load_action_replay(&selected);
                }
            }
            if !status.message.is_empty() {
                ui.label(&status.message);
            }
            if !self.hotseat.replay_status_message.is_empty() {
                ui.label(&self.hotseat.replay_status_message);
            }
        }
        let Some(_) = self.action_replay_status().filter(|status| status.viewing) else {
            return false;
        };
        let cancel = ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
        let fast_forward = ui.input_mut(|input| {
            let held = input.key_down(ui::Key::Space);
            //Held Space belongs to transport before any focused button sees it.
            input.count_and_consume_key(ui::Modifiers::NONE, ui::Key::Space);
            held
        });
        if cancel {
            self.action_replay_command(ReplayCommand::Cancel);
            //No world preparation/paint after consumed Escape. The existing
            //owner restores the review control on the following normal frame.
            return true;
        }
        self.action_replay_command(ReplayCommand::SetFastForward(fast_forward));
        //A fresh child preserves this entire viewport even on the opening
        //frame, when the ordinary history buttons were already allocated.
        let mut world = ui.new_child(
            ui::UiBuilder::new()
                .id_salt("action-replay-world")
                .max_rect(viewport),
        );
        self.draw_action_replay_world(&mut world);
        if let Some(status) = self.action_replay_status().filter(|status| status.viewing) {
            let save_message = self.hotseat.replay_status_message.clone();
            if let Some(action) = theme::paint(ui, viewport, &status, &save_message) {
                match action {
                    theme::TransportAction::Command(command) => self.action_replay_command(command),
                    theme::TransportAction::Save => self.save_action_replay(),
                }
            }
        }
        true
    }
}
