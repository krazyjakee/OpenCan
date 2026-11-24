//! Network between-rounds lobby: round victories, chat and footer actions.

use super::*;
use crate::desktop::multiplayer::modern::{MpField, MpLobby};
use chrome::scoped;

/// What the between-rounds page asked for this frame.
enum Act {
    Ready(bool),
    Say,
    Go,
    Apply,
    SaveReplay,
    AskLeave,
    Stay,
    Leave,
}

impl DesktopShell {
    pub(super) fn results_between_rounds(&mut self, kit: &mut Kit, area: Rect) {
        let Some(lobby) = self.mp_lobby() else {
            return;
        };
        let mut wins = self.mp_round_wins(lobby.setup.as_ref());
        // Most victories first, as the original list sorts by its header.
        wins.sort_by(|(a, a_wins), (b, b_wins)| b_wins.cmp(a_wins).then_with(|| a.cmp(b)));
        let rem = kit.rem;
        let gap = 0.9 * rem;
        let footer_height = 4.6 * rem;
        let body = Rect::from_min_max(
            area.min,
            pos2(area.right(), area.bottom() - footer_height - gap),
        );
        let split = body.left() + (body.width() - gap) * 0.42;
        let scores = Rect::from_min_max(body.min, pos2(split, body.bottom()));
        let chat = Rect::from_min_max(pos2(split + gap, body.top()), body.max);
        let footer = Rect::from_min_max(pos2(area.left(), body.bottom() + gap), area.max);
        let modal = self.menu.results.leave;

        let mut acts = Vec::new();
        let screen = kit.ui.ctx().content_rect();
        // The page's items sit below the Leave confirmation while it is open.
        let series = self.mp_series();
        round_scores(kit, scores, &wins, series.as_ref());
        self.between_rounds_chat(kit, chat, &lobby, &mut acts);
        self.between_rounds_footer(kit, footer, &lobby, &mut acts);
        if let Some(opened) = modal {
            scoped(kit, |kit| leave_modal(kit, screen, opened, &mut acts));
        }
        if kit.nav.actions.back && self.menu.dialog.is_none() {
            kit.nav.actions.back = false;
            if modal.is_some() {
                acts.push(Act::Stay);
            } else if lobby.starting {
                // Back cancels the start, as in the lobby.
                acts.push(Act::Leave);
            } else {
                acts.push(Act::AskLeave);
            }
        }
        self.menu.prompts = Some(if modal.is_some() {
            vec![(Action::Confirm, "Select"), (Action::Back, "Stay")]
        } else {
            vec![(Action::Confirm, "Select"), (Action::Back, "Leave")]
        });
        for act in acts {
            match act {
                Act::Ready(ready) => self.mp_set_ready(ready),
                Act::Say => self.mp_say(),
                Act::Go => {
                    kit.cue(Cue::Start);
                    self.mp_go();
                }
                Act::Apply => self.mp_apply(),
                Act::SaveReplay => self.mp_save_replay(),
                Act::AskLeave => {
                    kit.cue(Cue::Open);
                    self.menu.results.leave = Some(kit.anim.time);
                }
                Act::Stay => {
                    kit.cue(Cue::Back);
                    self.menu.results.leave = None;
                }
                Act::Leave => {
                    kit.cue(Cue::Back);
                    self.menu.results.leave = None;
                    self.mp_leave();
                }
            }
        }
    }

    fn between_rounds_chat(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = kit.panel(rect, Some("Chat"), 67);
        let row = 2.6 * rem;
        let entry = Rect::from_min_max(pos2(content.left(), content.bottom() - row), content.max);
        let log = Rect::from_min_max(content.min, pos2(content.right(), entry.top() - 0.5 * rem));
        online::chat_log(
            kit,
            log,
            &lobby.chat,
            "Good game! Say something to the other players.",
        );
        let send_width = 5.0 * rem;
        let field = Rect::from_min_max(
            entry.min,
            pos2(entry.right() - send_width - 0.4 * rem, entry.bottom()),
        );
        let entered = typed_enter(kit);
        kit.text_field(
            Id::new("menu-rounds-chat"),
            field,
            self.mp_field(MpField::LobbyChat),
            "Message the game…",
            99,
            false,
        );
        let send = kit.button(
            Id::new("menu-rounds-send"),
            Rect::from_min_max(pos2(field.right() + 0.4 * rem, entry.top()), entry.max),
            "Send",
            ButtonStyle::Small,
            !lobby.starting,
        );
        if send.activated || (entered && !lobby.starting) {
            acts.push(Act::Say);
        }
    }

    fn between_rounds_footer(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        kit.paper(rect, 1.0 * rem, 71);
        let row = rect.shrink2(vec2(1.2 * rem, 0.0));
        let height = 2.6 * rem;
        let mut right = row.right();
        let mut slot = |width: f32| {
            let r = Rect::from_min_size(
                pos2(right - width, row.center().y - height / 2.0),
                vec2(width, height),
            );
            right = r.left() - 0.5 * rem;
            r
        };
        let enabled = !lobby.starting;
        if kit
            .button(
                Id::new("menu-rounds-leave"),
                slot(5.4 * rem),
                "Leave",
                ButtonStyle::Ghost,
                true,
            )
            .activated
        {
            acts.push(if lobby.starting {
                Act::Leave
            } else {
                Act::AskLeave
            });
        }
        let go_id = Id::new("menu-rounds-go");
        let ready_id = Id::new("menu-rounds-ready");
        if lobby.host {
            let go = kit.button(
                go_id,
                slot(5.0 * rem),
                "Go!",
                ButtonStyle::Primary,
                enabled && lobby.blocker.is_none() && !lobby.pending,
            );
            if lobby.pending {
                refused(
                    kit,
                    &go,
                    "Apply your changes first",
                    Some("Everyone confirms them again"),
                );
            } else {
                refused(kit, &go, "Not ready to start", lobby.blocker.as_deref());
            }
            if go.activated {
                acts.push(Act::Go);
            }
            if lobby.pending
                && kit
                    .button(
                        Id::new("menu-rounds-apply"),
                        slot(5.4 * rem),
                        "Apply",
                        ButtonStyle::Primary,
                        enabled,
                    )
                    .activated
            {
                acts.push(Act::Apply);
            }
        }
        if lobby.replay
            && kit
                .button(
                    Id::new("menu-rounds-replay"),
                    slot(7.4 * rem),
                    "Save replay",
                    ButtonStyle::Ghost,
                    true,
                )
                .activated
        {
            acts.push(Act::SaveReplay);
        }
        let mut ready = lobby.ready;
        if kit.toggle(
            ready_id,
            slot(9.0 * rem),
            "Ready",
            &mut ready,
            enabled && lobby.can_ready,
        ) {
            acts.push(Act::Ready(ready));
        }
        kit.nav.prefer(if lobby.host { go_id } else { ready_id });
        // Status on the left: the latest message, else why the round can't
        // start yet, else whose move it is.
        let status = Rect::from_min_max(row.min, pos2(right, row.bottom()));
        let message = self.mp_message().to_owned();
        let text = if lobby.starting {
            "Starting the next round…".to_owned()
        } else if !message.is_empty() {
            message
        } else if let Some(note) = &lobby.note {
            note.clone()
        } else if lobby.host {
            "Press Go! for the next round.".to_owned()
        } else {
            "Waiting for the host to start the next round.".to_owned()
        };
        let painter = kit.painter().with_clip_rect(status);
        let galley = painter.layout(text, theme::body(0.8 * rem), theme::INK, status.width());
        let top = (status.center().y - galley.size().y / 2.0).max(status.top());
        painter.galley(pos2(status.left(), top), galley, theme::INK);
    }
}

/// Round victories in a network series, most first, under the series line
/// (#33): its target and rounds played, or the decided winner.
fn round_scores(
    kit: &mut Kit,
    rect: Rect,
    wins: &[(String, Option<u8>)],
    series: Option<&crate::desktop::multiplayer::MpSeries>,
) {
    let rem = kit.rem;
    let mut content = kit.panel(rect, Some("Round victories"), 59);
    let painter = kit.painter().with_clip_rect(content);
    let row_height = 2.4 * rem;
    if let Some(series) = series {
        let decided = series.winner.is_some();
        let mut line = crate::desktop::multiplayer::series_text(series);
        if decided {
            line.push_str(". The next round starts a new series.");
        } else if series.rounds > 0 {
            line.push_str(&format!(
                " · {} {} played",
                series.rounds,
                if series.rounds == 1 {
                    "round"
                } else {
                    "rounds"
                }
            ));
        }
        let bounds = Rect::from_min_size(content.min, vec2(content.width(), 2.0 * rem));
        theme::text_in(
            &painter,
            bounds.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(0.0, 0.5),
            &line,
            if decided { 1.05 * rem } else { 0.85 * rem },
            if decided {
                TextStyle::DisplayPlain(theme::CRIMSON_DEEP)
            } else {
                TextStyle::Plain(theme::INK_SOFT)
            },
        );
        kit.describe(
            Id::new("menu-rounds-series"),
            bounds,
            ui::WidgetType::Label,
            &line,
            true,
        );
        content.min.y += 2.2 * rem;
    }
    if wins.is_empty() {
        theme::text_in(
            &painter,
            content,
            vec2(0.5, 0.2),
            "The teams appear once the host's Setup arrives.",
            0.85 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        return;
    }
    let best = wins.iter().filter_map(|(_, wins)| *wins).max().unwrap_or(0);
    let mut y = content.top();
    for (index, (name, count)) in wins.iter().enumerate() {
        let bounds =
            Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), row_height));
        if best > 0 && *count == Some(best) {
            theme::rounded(
                &painter,
                bounds.shrink2(vec2(0.0, 0.15 * rem)),
                0.5 * rem,
                Fill::Solid(theme::with_alpha(theme::GOLD, 0.45)),
            );
        }
        theme::text_in(
            &painter,
            bounds.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(0.0, 0.5),
            name,
            1.05 * rem,
            TextStyle::DisplayPlain(theme::INK),
        );
        let value = count.map_or_else(|| "—".to_owned(), |count| count.to_string());
        theme::text_in(
            &painter,
            bounds.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(1.0, 0.5),
            &value,
            1.15 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );
        kit.describe(
            Id::new(("menu-rounds-team", index)),
            bounds,
            ui::WidgetType::Label,
            &format!("{name}: {value} round wins"),
            true,
        );
        y += row_height;
        if y > content.bottom() {
            break;
        }
    }
}

fn leave_modal(kit: &mut Kit, screen: Rect, opened: f64, acts: &mut Vec<Act>) {
    let rem = kit.rem;
    let inner = kit.modal_box(
        screen,
        vec2(30.0 * rem, 12.0 * rem),
        "Leave the game?",
        None,
        opened,
    );
    let painter = kit.painter();
    theme::text_in(
        &painter,
        Rect::from_min_size(inner.min, vec2(inner.width(), 1.6 * rem)),
        vec2(0.5, 0.5),
        "You return to the Online menu; the others play on.",
        0.95 * rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
    let width = (inner.width() - 0.8 * rem) / 2.0;
    let top = inner.bottom() - 3.0 * rem;
    let stay_id = Id::new("menu-rounds-stay");
    kit.nav.prefer(stay_id);
    if kit
        .button(
            stay_id,
            Rect::from_min_size(pos2(inner.left(), top), vec2(width, 3.0 * rem)),
            "Stay",
            ButtonStyle::Ghost,
            true,
        )
        .activated
    {
        acts.push(Act::Stay);
    }
    if kit
        .button(
            Id::new("menu-rounds-confirm-leave"),
            Rect::from_min_size(pos2(inner.right() - width, top), vec2(width, 3.0 * rem)),
            "Leave",
            ButtonStyle::Danger,
            true,
        )
        .activated
    {
        acts.push(Act::Leave);
    }
}
