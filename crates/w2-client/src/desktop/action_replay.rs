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
        let immersive = self.game_input.immersive && !self.game_input.controls_open;
        if !status.viewing && immersive {
            if shortcut && status.manual_available {
                self.action_replay_command(ReplayCommand::Request);
            }
            return false;
        }
        if !status.viewing {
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
            if !status.message.is_empty() {
                ui.label(&status.message);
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
        if let Some(status) = self.action_replay_status().filter(|status| status.viewing)
            && let Some(command) = theme::paint(ui, viewport, &status)
        {
            self.action_replay_command(command);
        }
        true
    }
}
