//! Lobby footer bar and modal overlays (connecting, password, starting, leave).

use super::*;

impl DesktopShell {
    pub(super) fn lobby_footer(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let painter = kit.painter();
        painter.line_segment(
            [rect.left_top(), rect.right_top()],
            ui::Stroke::new(1.0, theme::DIVIDER),
        );
        let row = Rect::from_min_max(pos2(rect.left(), rect.top() + 0.5 * rem), rect.max);
        let height = 2.4 * rem;
        let mut right = row.right();
        let mut button = |kit: &mut Kit, id: &str, label: &str, width: f32, style, enabled| {
            let r = Rect::from_min_size(
                pos2(right - width, row.center().y - height / 2.0),
                vec2(width, height),
            );
            right = r.left() - 0.45 * rem;
            kit.button(Id::new(("online-lobby", id)), r, label, style, enabled)
        };
        let enabled = !lobby.starting;
        let leave = button(kit, "leave", "Leave", 5.0 * rem, ButtonStyle::Ghost, true);
        if leave.activated {
            self.online_open(kit, Modal::Leave);
        }
        if lobby.host {
            let go = button(
                kit,
                "go",
                "Go!",
                4.2 * rem,
                ButtonStyle::Primary,
                enabled && lobby.blocker.is_none() && !lobby.pending,
            );
            if lobby.pending {
                refused(
                    kit,
                    &go,
                    "Apply your changes first",
                    "Everyone confirms them again",
                );
            } else if let Some(blocker) = &lobby.blocker {
                refused(kit, &go, "Not ready to start", blocker);
            }
            if go.activated {
                acts.push(Act::Go);
            }
            let open = lobby.policy.is_some_and(|policy| policy.open);
            let door = button(
                kit,
                "door",
                if open { "Close door" } else { "Open door" },
                6.6 * rem,
                ButtonStyle::Primary,
                enabled,
            );
            if door.activated {
                acts.push(Act::Door(!open));
            }
            let apply = button(
                kit,
                "apply",
                "Apply",
                5.0 * rem,
                ButtonStyle::Primary,
                enabled && lobby.pending,
            );
            if apply.activated {
                acts.push(Act::Apply);
            }
            let cancel = button(
                kit,
                "cancel",
                "Cancel changes",
                8.2 * rem,
                ButtonStyle::Ghost,
                enabled && lobby.staged,
            );
            if cancel.activated {
                acts.push(Act::Cancel);
            }
        }
        if lobby.replay {
            let save = button(
                kit,
                "replay",
                "Save replay",
                7.0 * rem,
                ButtonStyle::Ghost,
                true,
            );
            if save.activated {
                acts.push(Act::SaveReplay);
            }
        }
        let ready_rect = Rect::from_min_size(
            pos2(right - 6.2 * rem, row.center().y - height / 2.0),
            vec2(6.2 * rem, height),
        );
        right = ready_rect.left() - 0.6 * rem;
        let id = Id::new("online-lobby-ready");
        let can = enabled && lobby.can_ready;
        let state = kit.item(id, ready_rect, focus::Kind::Button, can);
        kit.describe(id, ready_rect, ui::WidgetType::Checkbox, "Ready", can);
        let tick = Rect::from_min_size(
            pos2(
                ready_rect.left() + 0.4 * rem,
                ready_rect.center().y - 0.7 * rem,
            ),
            vec2(1.4 * rem, 1.4 * rem),
        );
        if state.focused {
            theme::rounded(
                &painter,
                ready_rect,
                0.6 * rem,
                Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
            );
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(ready_rect, 0.6 * rem),
                2.0,
                theme::CRIMSON,
            );
        }
        let alpha = if can { 1.0 } else { 0.45 };
        theme::rounded(
            &painter,
            tick,
            0.3 * rem,
            Fill::Solid(theme::with_alpha(theme::WHITE, alpha)),
        );
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(tick, 0.3 * rem),
            2.0,
            theme::with_alpha(theme::INPUT_BORDER, alpha),
        );
        if lobby.ready {
            painter.add(ui::Shape::line(
                vec![
                    tick.left_center() + vec2(0.25 * rem, 0.0),
                    tick.center_bottom() - vec2(0.1 * rem, 0.3 * rem),
                    tick.right_top() + vec2(-0.25 * rem, 0.3 * rem),
                ],
                ui::Stroke::new(0.22 * rem, theme::CRIMSON),
            ));
        }
        theme::text_in(
            &painter,
            Rect::from_min_max(
                pos2(tick.right() + 0.5 * rem, ready_rect.top()),
                ready_rect.max,
            ),
            vec2(0.0, 0.5),
            "Ready",
            1.0 * rem,
            TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
        );
        refused(
            kit,
            &state,
            "Not ready yet",
            lobby.note.as_deref().unwrap_or("Wait for the host's Setup"),
        );
        if state.activated {
            kit.cue(Cue::Toggle);
            acts.push(Act::Ready(!lobby.ready));
        }
        let status = Rect::from_min_max(row.min, pos2(right, row.bottom()));
        let message = self.mp_message().to_owned();
        let text = if !message.is_empty() {
            message
        } else if let Some(note) = &lobby.note {
            note.clone()
        } else if lobby.host {
            "Configure the game, open the door to invite players, then close it before Go."
                .to_owned()
        } else {
            "Only the host can change the setup or start the match.".to_owned()
        };
        let clipped = painter.with_clip_rect(status);
        let galley = clipped.layout(text, theme::body(0.75 * rem), theme::INK, status.width());
        let lines = galley.size().y;
        let pending = lobby.pending.then_some("Changes pending · Apply to share");
        let total = lines + pending.map_or(0.0, |_| 1.1 * rem);
        let top = (status.center().y - total / 2.0).max(status.top());
        clipped.galley(pos2(status.left(), top), galley, theme::INK);
        if let Some(pending) = pending {
            theme::text(
                &clipped,
                pos2(status.left(), top + lines + 0.1 * rem),
                pending,
                0.75 * rem,
                TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
            );
        }
    }

    pub(super) fn lobby_overlay(
        &mut self,
        kit: &mut Kit,
        screen: Rect,
        overlay: Overlay,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let (title, size) = match overlay {
            Overlay::Connecting => ("Connecting…", vec2(32.0 * rem, 15.0 * rem)),
            Overlay::Password => ("Game password", vec2(34.0 * rem, 20.0 * rem)),
            Overlay::Starting => ("Starting the match…", vec2(36.0 * rem, 20.0 * rem)),
            Overlay::Leave => ("Leave the game?", vec2(34.0 * rem, 18.0 * rem)),
        };
        let opened = match (overlay, self.menu.online.modal) {
            (Overlay::Leave, Some((_, opened))) => opened,
            _ => 0.0,
        };
        let inner = kit.modal_box(screen, size, title, None, opened);
        let painter = kit.painter();
        let text = match overlay {
            Overlay::Connecting => format!(
                "Waiting for the host to let you in. {}",
                lobby.connecting.map(clock).unwrap_or_default()
            ),
            Overlay::Password => "This game needs a password to join.".to_owned(),
            Overlay::Starting if lobby.waiting.is_empty() => {
                "Everyone has confirmed. The match is about to begin.".to_owned()
            }
            Overlay::Starting => format!("Waiting for: {}", lobby.waiting.join(", ")),
            Overlay::Leave if lobby.host => {
                "The game closes for everyone in it. Your own Setup and teams are kept.".to_owned()
            }
            Overlay::Leave => {
                "You return to the game list. Your own Setup and teams are kept.".to_owned()
            }
        };
        let height = theme::paragraph(
            &painter,
            inner.min,
            inner.width(),
            &text,
            1.0 * rem,
            theme::INK,
        );
        // The connecting and starting messages repeat the text above.
        if !self.mp_message().is_empty() && overlay == Overlay::Password {
            theme::paragraph(
                &painter,
                pos2(inner.left(), inner.top() + height + 0.4 * rem),
                inner.width(),
                self.mp_message(),
                0.8 * rem,
                theme::INK_SOFT,
            );
        }
        let y = inner.bottom() - 3.0 * rem;
        let left = Rect::from_min_size(
            pos2(inner.center().x - 0.5 * rem - 9.0 * rem, y),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let right = Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, y),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let single = Rect::from_center_size(
            pos2(inner.center().x, y + 1.5 * rem),
            vec2(10.0 * rem, 3.0 * rem),
        );
        match overlay {
            Overlay::Connecting | Overlay::Starting => {
                kit.nav.prefer(Id::new("online-overlay-cancel"));
                let cancel = kit.button(
                    Id::new("online-overlay-cancel"),
                    single,
                    if overlay == Overlay::Starting {
                        "Cancel start"
                    } else {
                        "Cancel"
                    },
                    ButtonStyle::Ghost,
                    true,
                );
                if cancel.activated {
                    acts.push(Act::Leave);
                }
            }
            Overlay::Password => {
                let field = Rect::from_min_size(
                    pos2(inner.left(), inner.top() + height + 2.0 * rem),
                    vec2(inner.width(), 2.8 * rem),
                );
                let (entered, _) = self.online_field(
                    kit,
                    Id::new("online-game-password"),
                    field,
                    Text::Shared(mp::MpField::GamePassword),
                    "Password",
                    64,
                    false,
                );
                let leave = kit.button(
                    Id::new("online-password-leave"),
                    left,
                    "Leave",
                    ButtonStyle::Ghost,
                    true,
                );
                let join = kit.button(
                    Id::new("online-password-join"),
                    right,
                    "Join",
                    ButtonStyle::Primary,
                    true,
                );
                if join.activated || entered {
                    acts.push(Act::Password);
                }
                if leave.activated {
                    acts.push(Act::Leave);
                }
            }
            Overlay::Leave => {
                let stay = kit.button(
                    Id::new("online-leave-stay"),
                    left,
                    "Stay",
                    ButtonStyle::Ghost,
                    true,
                );
                let leave = kit.button(
                    Id::new("online-leave-go"),
                    right,
                    "Leave",
                    ButtonStyle::Primary,
                    true,
                );
                if stay.activated {
                    self.online_close(kit);
                }
                if leave.activated {
                    acts.push(Act::Leave);
                }
            }
        }
    }
}
