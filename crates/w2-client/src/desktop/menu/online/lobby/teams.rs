//! Lobby team slot list and joiner team-library offering controls.

use super::*;

fn member_name(lobby: &MpLobby, peer: PeerId) -> String {
    lobby
        .members
        .iter()
        .find(|member| member.peer == peer)
        .map_or_else(
            || format!("Player {}", peer.0),
            |member| member.name.clone(),
        )
}

impl DesktopShell {
    pub(super) fn lobby_teams(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Teams");
        let controls = if lobby.host { 2.4 * rem } else { 5.2 * rem };
        let list = Rect::from_min_max(
            content.min,
            pos2(content.right(), content.bottom() - controls - 0.4 * rem),
        );
        let row = 2.3 * rem;
        let mut y = list.top();
        for (index, slot) in lobby.slots.iter().enumerate() {
            if y + row > list.bottom() + 1.0 {
                break;
            }
            let r = Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), row));
            y += row;
            let mine = slot.owner == SlotOwner::Peer(lobby.local);
            let open = slot.owner == SlotOwner::Open;
            let id = Id::new(("online-slot", index));
            let state = kit.item(
                id,
                r,
                focus::Kind::Button,
                !lobby.starting && (open || mine),
            );
            let owner = match slot.owner {
                SlotOwner::Open => "Open · choose to play".to_owned(),
                SlotOwner::Cpu => "Computer".to_owned(),
                SlotOwner::Peer(_) if mine => "You · choose to give up".to_owned(),
                SlotOwner::Peer(peer) => member_name(lobby, peer),
            };
            kit.describe(
                id,
                r,
                ui::WidgetType::Button,
                &format!("{}: {owner}", slot.team),
                open || mine,
            );
            let painter = kit.painter();
            if state.focused {
                theme::rounded(
                    &painter,
                    r,
                    0.4 * rem,
                    Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
                );
                theme::stroke_outline(
                    &painter,
                    &theme::rounded_outline(r, 0.4 * rem),
                    2.0,
                    theme::CRIMSON,
                );
            }
            painter.line_segment(
                [pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())],
                ui::Stroke::new(1.0, theme::with_alpha(theme::DIVIDER, 0.35)),
            );
            let alpha = if open { 0.65 } else { 1.0 };
            theme::text_in(
                &painter,
                Rect::from_min_size(r.min + vec2(0.3 * rem, 0.0), vec2(1.2 * rem, row)),
                vec2(0.5, 0.5),
                &(index + 1).to_string(),
                1.0 * rem,
                TextStyle::DisplayPlain(theme::with_alpha(theme::CRIMSON_DEEP, alpha)),
            );
            let text = Rect::from_min_max(pos2(r.left() + 1.9 * rem, r.top()), r.max);
            let team = if slot.team.is_empty() {
                "Open team slot"
            } else {
                slot.team.as_str()
            };
            theme::text(
                &painter.with_clip_rect(text),
                pos2(text.left(), text.top() + 0.2 * rem),
                team,
                0.82 * rem,
                TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
            );
            theme::text(
                &painter.with_clip_rect(text),
                pos2(text.left(), text.top() + 1.2 * rem),
                &owner,
                0.68 * rem,
                TextStyle::Plain(theme::with_alpha(theme::INK_SOFT, alpha)),
            );
            if state.activated {
                acts.push(if open {
                    Act::Claim(index)
                } else {
                    Act::Release(index)
                });
            }
        }
        if lobby.slots.is_empty() {
            theme::paragraph(
                &kit.painter(),
                list.min,
                list.width(),
                "The host's teams appear here.",
                0.8 * rem,
                theme::INK_SOFT,
            );
        }
        let controls = Rect::from_min_max(
            pos2(content.left(), content.bottom() - controls),
            content.max,
        );
        if lobby.host {
            theme::paragraph(
                &kit.painter(),
                controls.min,
                controls.width(),
                "Your teams come from your Play setup. Choose one to play it.",
                0.72 * rem,
                theme::INK_SOFT,
            );
            return;
        }
        // A joiner brings teams from its own library.
        let per_player = lobby
            .policy
            .map_or(1, |policy| usize::from(policy.teams_per_player));
        let half = 2.4 * rem;
        let pick_row = Rect::from_min_size(controls.min, vec2(controls.width(), half));
        let remove = Rect::from_min_max(
            pos2(controls.left(), controls.bottom() - half),
            controls.max,
        );
        let add_width = 6.4 * rem;
        let pick = Rect::from_min_max(
            pick_row.min,
            pos2(pick_row.right() - add_width - 0.4 * rem, pick_row.bottom()),
        );
        let library = &lobby.library;
        let chosen = if library.is_empty() {
            None
        } else {
            Some(self.menu.online.team_pick.min(library.len() - 1))
        };
        let value = chosen.map_or_else(
            || "No teams".to_owned(),
            |index| {
                let name = &library[index];
                if lobby.confirmed.contains(&index) {
                    format!("{name} · in game")
                } else if lobby.offered.contains(&index) {
                    format!("{name} · offered")
                } else {
                    name.clone()
                }
            },
        );
        let step = kit.carousel(Id::new("online-team-pick"), pick, "Your team", &value);
        if step != 0 && !library.is_empty() {
            let count = library.len() as i32;
            let at = chosen.unwrap_or(0) as i32;
            self.menu.online.team_pick = (at + step).rem_euclid(count) as usize;
        }
        let can_add = !lobby.starting
            && chosen.is_some_and(|index| !lobby.offered.contains(&index))
            && lobby.offered.len() < per_player;
        let add = kit.button(
            Id::new("online-team-add"),
            Rect::from_min_max(pos2(pick.right() + 0.4 * rem, pick_row.top()), pick_row.max),
            "Add my team",
            ButtonStyle::Small,
            can_add,
        );
        let (why, sub) = if library.is_empty() {
            ("Your team library is empty", "Make a team in Teams first")
        } else if chosen.is_some_and(|index| lobby.offered.contains(&index)) {
            ("That team is already offered", "")
        } else {
            (
                "Team limit reached",
                "The host allows fewer teams per player",
            )
        };
        refused(kit, &add, why, sub);
        if add.activated
            && let Some(index) = chosen
        {
            let mut offered = lobby.offered.clone();
            offered.push(index);
            acts.push(Act::Offer(offered));
        }
        let own = lobby
            .slots
            .iter()
            .position(|slot| slot.owner == SlotOwner::Peer(lobby.local));
        let remove = kit.button(
            Id::new("online-team-remove"),
            remove,
            "Remove my team",
            ButtonStyle::Ghost,
            !lobby.starting && (!lobby.offered.is_empty() || own.is_some()),
        );
        if remove.activated {
            if lobby.offered.is_empty() {
                if let Some(slot) = own {
                    acts.push(Act::Release(slot));
                }
            } else {
                let mut offered = lobby.offered.clone();
                offered.pop();
                acts.push(Act::Offer(offered));
            }
        }
    }
}
