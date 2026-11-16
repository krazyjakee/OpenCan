//! Original425bc2/425d27 use dialog327 and the shared themed confirmation.
use super::*;

impl DesktopShell {
    /// The music file for CD `track`, by the player's music-file rule.
    pub(in crate::desktop) fn music_track_path(
        &self,
        track: u8,
    ) -> Result<w2_assets::AssetPath, String> {
        self.menu_panel
            .settings
            .cd
            .music
            .path(track, self.source.as_deref())
    }

    /// Help or About is open over Home.
    pub(in crate::desktop) fn frontend_document_open(&self) -> bool {
        self.menu_panel.help.open || self.menu_panel.about.open
    }

    pub(in crate::desktop) fn frontend_exit_pending(&self) -> bool {
        self.menu_panel.modal == Some(Action::Exit)
    }

    pub(in crate::desktop) fn request_frontend_exit(&mut self, ctx: &ui::Context) {
        if !self.frontend_exit_pending() {
            self.menu_panel.exit_origin = ctx.memory(|memory| memory.focused());
            self.menu_panel.exit_deadline = None;
            self.menu_panel.modal = Some(Action::Exit);
        }
    }

    pub(in crate::desktop) fn show_frontend_pending_exit(&mut self, ctx: &ui::Context) {
        if self.frontend_exit_pending() {
            self.show_frontend_exit_confirmation(ctx);
        }
    }

    pub(super) fn show_frontend_exit_confirmation(&mut self, ctx: &ui::Context) {
        let now = ctx.input(|input| input.time);
        if let Some(deadline) = self.menu_panel.exit_deadline {
            if now >= deadline {
                self.menu_panel.exit_deadline = None;
                self.menu_panel.modal = None;
                self.menu_panel.exit_origin = None;
                self.worker.cancel();
                ctx.send_viewport_cmd(ui::ViewportCommand::Close);
                return;
            }
            ctx.request_repaint_after(Duration::from_secs_f64((deadline - now).min(0.05)));
        }
        let title = self
            .menu_panel
            .original_string(17)
            .unwrap_or("Exit Worms 2")
            .to_owned();
        let question = self
            .menu_panel
            .original_string(0x85c)
            .unwrap_or("Exit Worms 2?")
            .to_owned();
        let yes = self
            .menu_panel
            .original_string(140)
            .unwrap_or("Yes")
            .to_owned();
        let no = self
            .menu_panel
            .original_string(141)
            .unwrap_or("No")
            .to_owned();
        let background = self.menu_panel.original_texture(260).cloned();
        let declaration = dialog_geometry::Layout::new(&self.menu_panel, 327, ui::Pos2::ZERO);
        // Older39/43-template caches do not contain327. Their pinned source
        // profile keeps Yes as the default and No as the cancel action; a
        // supplied template owns those declarations, including their absence.
        let supplied = self.menu_panel.original_template(327).is_some();
        let default = if supplied {
            declaration.default_button()
        } else {
            Some(1)
        };
        let cancel = if supplied {
            declaration.cancel_button()
        } else {
            Some(2)
        };
        let response =
            ui::Modal::new(ui::Id::new("original-home-exit-confirmation")).show(ctx, |ui| {
                //327 owns its font even when opened above another template.
                declaration.apply_font(ui);
                if self.menu_panel.exit_deadline.is_some() {
                    ui.disable();
                }
                ui.label(title);
                // Dialog327's pinned fallback is186x71 DU. Outer scrolling
                // preserves selected source controls in smaller logical
                // viewports and with enlarged user text.
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(140.0)
                    .show(ui, |ui| {
                        let (body, _) =
                            ui.allocate_exact_size(declaration.size([186, 71]), ui::Sense::hover());
                        let layout = dialog_geometry::Layout::new(&self.menu_panel, 327, body.min);
                        if let Some(background) = &background {
                            ui.painter().image(
                                background.id(),
                                body,
                                //40e418 selects260 with source offset(0,20).
                                ui::Rect::from_min_max(
                                    ui::pos2(0.0, 20.0 / background.size_vec2().y),
                                    ui::pos2(1.0, 1.0),
                                ),
                                ui::Color32::WHITE,
                            );
                        }
                        layout.at(ui, 1299, [7, 7, 172, 40], |ui| {
                            ui.label(question);
                        });
                        let accept =
                            ui.put(layout.control(1, [7, 50, 75, 14]), ui::Button::new(yes));
                        layout.track(1, &accept);
                        if default == Some(1) {
                            controls::default_focus(ui, &accept);
                        }
                        controls::focus(ui, &accept);
                        let reject =
                            ui.put(layout.control(2, [104, 50, 75, 14]), ui::Button::new(no));
                        layout.track(2, &reject);
                        if default == Some(2) {
                            controls::default_focus(ui, &reject);
                        }
                        controls::focus(ui, &reject);
                        layout.finish(ui);
                        if accept.clicked() {
                            Some(true)
                        } else if reject.clicked() {
                            Some(false)
                        } else {
                            None
                        }
                    })
                    .inner
            });
        if response.inner == Some(true) {
            self.request_frontend_waveform(2);
            // Original425bc2 waits600ms after Yes. Keep that sound window
            // without blocking the native input/worker event loop.
            self.menu_panel.exit_deadline = Some(now + 0.6);
            ctx.request_repaint();
        } else if self.menu_panel.exit_deadline.is_none()
            && (response.inner == Some(false) || (cancel == Some(2) && response.should_close()))
        {
            self.request_frontend_waveform(25);
            self.menu_panel.modal = None;
            if self.shell.view() == View::Home {
                self.menu_panel.restore_action = Some(Action::Exit);
            }
            if let Some(origin) = self.menu_panel.exit_origin.take() {
                ctx.memory_mut(|memory| memory.request_focus(origin));
            }
        }
    }
}
