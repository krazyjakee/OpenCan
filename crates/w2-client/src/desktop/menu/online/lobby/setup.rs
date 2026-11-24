//! Lobby landscape preview and game settings grid.

use super::*;
use crate::scheme_library::SchemeKind;

/// An option word of the shared scheme.
fn option_word(setup: &crate::network_lobby::NetworkSetup, word: usize) -> Option<i32> {
    let options = w2_formats::schemes::OptionScheme::parse(setup.options.as_deref()?).ok()?;
    Some(options.raw_word_at(word)? as i32)
}

/// Worms per team: one number when every team has the same.
fn worms_per_team(setup: &crate::network_lobby::NetworkSetup, teams: usize) -> String {
    let counts: Vec<u8> = setup.choices[..teams.min(6)]
        .iter()
        .copied()
        .filter(|count| *count > 0)
        .collect();
    match counts.first() {
        Some(first) if counts.iter().all(|count| count == first) => first.to_string(),
        Some(_) => "Mixed".to_owned(),
        None => "—".to_owned(),
    }
}

impl DesktopShell {
    pub(super) fn lobby_landscape(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Landscape");
        let painter = kit.painter();
        let link = lobby.host.then(|| {
            Rect::from_min_max(
                pos2(content.left(), content.bottom() - 1.8 * rem),
                content.max,
            )
        });
        let text_room = 3.4 * rem + link.map_or(0.0, |_| 1.8 * rem);
        let height = (content.width() * 696.0 / 1920.0).min(content.height() - text_room);
        let preview = Rect::from_min_size(content.min, vec2(content.width(), height.max(0.0)));
        theme::rounded(&painter, preview, 0.3 * rem, Fill::Solid(theme::SKY));
        match self.lobby_preview(kit, lobby) {
            Some(texture) => {
                painter.image(
                    texture,
                    preview.shrink(1.0),
                    theme::full_uv(),
                    Color32::WHITE,
                );
            }
            None if lobby.setup.is_some() => {
                theme::text_in(
                    &painter,
                    preview,
                    vec2(0.5, 0.5),
                    "Building the landscape…",
                    0.8 * rem,
                    TextStyle::Plain(theme::with_alpha(theme::WHITE, 0.7)),
                );
            }
            None => {}
        }
        let (name, detail) = match &lobby.setup {
            Some(setup) => match &setup.terrain {
                Some(recipe) => (
                    "Terrain editor landscape".to_owned(),
                    format!(
                        "{} theme · {} water",
                        file_name(&recipe.settings.theme),
                        file_name(&recipe.settings.water)
                    ),
                ),
                // Data/land.dat is the landscape last generated in Setup.
                None if file_name(&setup.landscape.path).eq_ignore_ascii_case("land.dat") => {
                    ("Current landscape".to_owned(), setup.landscape.path.clone())
                }
                None => (file_name(&setup.landscape.path).to_owned(), String::new()),
            },
            None => ("Waiting for the host's Setup".to_owned(), String::new()),
        };
        let mut y = preview.bottom() + 0.5 * rem;
        let size = theme::fit_size(
            painter.ctx(),
            &name,
            0.95 * rem,
            content.width(),
            TextStyle::DisplayPlain(theme::INK),
        );
        theme::text(
            &painter,
            pos2(content.left(), y),
            &name,
            size,
            TextStyle::DisplayPlain(theme::INK),
        );
        y += 1.4 * rem;
        if !detail.is_empty() {
            theme::text(
                &painter.with_clip_rect(content),
                pos2(content.left(), y),
                &detail,
                0.75 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
        }
        if let Some(link) = link {
            let state = kit.button(
                Id::new("online-lobby-edit-setup"),
                link,
                "Change in Play setup ›",
                ButtonStyle::Link,
                !lobby.starting,
            );
            if state.activated {
                acts.push(Act::EditSetup);
            }
        }
    }

    /// The shared landscape's picture: the joiner's Setup check builds it;
    /// the host's is built here from the Setup it shares.
    fn lobby_preview(&mut self, kit: &Kit, lobby: &MpLobby) -> Option<ui::TextureId> {
        let setup = lobby.setup.as_ref()?;
        let digest = setup.digest().ok()?;
        let state = &mut self.menu.online;
        if let Some((key, texture)) = &state.preview
            && *key == digest
        {
            return Some(texture.id());
        }
        let ctx = kit.ui.ctx().clone();
        let upload = |image: &ui::ColorImage, state: &mut OnlineState| {
            let texture = ctx.load_texture(
                "online-lobby-landscape",
                image.clone(),
                ui::TextureOptions::LINEAR,
            );
            let id = texture.id();
            state.preview = Some((digest, texture));
            id
        };
        if !lobby.host {
            let (key, image) = self.mp_guest_preview()?;
            return (key == digest).then(|| upload(&image, &mut self.menu.online));
        }
        match &self.menu.online.preview_job {
            Some((key, receiver)) if *key == digest => match receiver.try_recv() {
                Ok(Ok(image)) => {
                    self.menu.online.preview_job = None;
                    Some(upload(&image, &mut self.menu.online))
                }
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    // Keep the failed digest so it is not rebuilt every frame.
                    self.menu.online.preview_job = None;
                    self.menu.online.preview = None;
                    self.menu.online.preview_failed = Some(digest);
                    None
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    None
                }
            },
            _ if self.menu.online.preview_failed == Some(digest) => None,
            _ => {
                let job = self.mp_preview_job(setup);
                self.menu.online.preview_job = job.map(|receiver| (digest, receiver));
                None
            }
        }
    }

    pub(super) fn lobby_settings(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = pane(kit, rect, "Game settings");
        let gap = 0.3 * rem;
        // The host's grid adds the password and scheme rows; rows shrink
        // rather than spill out of a short window.
        let rows = if lobby.settings.is_some() { 7.0 } else { 5.0 };
        let row = ((content.height() - (rows - 1.0) * gap) / rows).min(2.15 * rem);
        let [left, right] = columns(content, [1.0, 1.0], 0.55 * rem);
        let cell = |column: Rect, index: usize| {
            Rect::from_min_size(
                pos2(column.left(), content.top() + index as f32 * (row + gap)),
                vec2(column.width(), row),
            )
        };
        let wide =
            |index: usize| Rect::from_min_size(cell(left, index).min, vec2(content.width(), row));
        let setup = lobby.setup.as_ref();
        let teams = lobby.slots.len().max(1);
        let worms = setup.map_or_else(|| "—".to_owned(), |setup| worms_per_team(setup, teams));
        let word = |word: usize, unit: &str| {
            setup
                .and_then(|setup| option_word(setup, word))
                .map_or_else(|| "—".to_owned(), |value| format!("{value}{unit}"))
        };
        let (turn, round, energy) = (word(1, " s"), word(0, " min"), word(28, ""));
        // Victories Required (#33): the host's series target, part of the
        // confirmed offer and fixed while a series is in progress.
        let enabled = !lobby.starting;
        match &lobby.settings {
            Some(settings) => {
                let mut staged = settings.clone();
                // The name and password are staged with the rest until Apply.
                let name_id = Id::new("online-setting-name");
                if self.menu.online.typing_was != Some(name_id) && !lobby.staged {
                    self.menu.online.game_name = Some(
                        settings
                            .name
                            .clone()
                            .unwrap_or_else(|| lobby.game_name.clone()),
                    );
                }
                let default_name = self.mp_default_game_name();
                if self.lobby_text_row(
                    kit,
                    wide(0),
                    name_id,
                    ("Game name", default_name.as_str()),
                    Text::GameName,
                    crate::network_discovery::MAX_LISTED_NAME,
                ) {
                    staged.name = self.menu.online.game_name.clone();
                }
                let allowed = small_stepper(
                    kit,
                    Id::new("online-setting-allowed"),
                    cell(left, 1),
                    "Teams allowed",
                    &settings.teams_allowed.to_string(),
                    enabled,
                );
                let per = small_stepper(
                    kit,
                    Id::new("online-setting-per-player"),
                    cell(right, 1),
                    "Teams per player",
                    &settings.teams_per_player.to_string(),
                    enabled,
                );
                if allowed != 0 {
                    staged.teams_allowed =
                        (i32::from(settings.teams_allowed) + allowed).clamp(2, 6) as u8;
                }
                if per != 0 {
                    staged.teams_per_player = (i32::from(settings.teams_per_player) + per)
                        .clamp(1, i32::from(w2_net::lobby::MAX_TEAMS_PER_PLAYER))
                        as u8;
                }
                if (allowed != 0 || per != 0) && staged == *settings {
                    kit.cue(Cue::Denied);
                }
                info_row(kit, cell(left, 2), "Worms per team", &worms);
                info_row(kit, cell(right, 2), "Turn time", &turn);
                info_row(kit, cell(left, 3), "Round time", &round);
                info_row(kit, cell(right, 3), "Starting energy", &energy);
                let password_id = Id::new("online-setting-password");
                if self.menu.online.typing_was != Some(password_id) && !lobby.staged {
                    self.menu.online.password = Some(settings.password.clone().unwrap_or_default());
                }
                if self.lobby_text_row(
                    kit,
                    wide(4),
                    password_id,
                    ("Password", "None: anyone may join"),
                    Text::Password,
                    w2_net::lobby::MAX_NAME_BYTES,
                ) {
                    staged.password = self.menu.online.password.clone();
                }
                // The schemes are the host's Play setup, shared on Apply;
                // loading one needs that screen, so the rows open it.
                for (column, id, label, kind) in [
                    (
                        left,
                        "online-setting-options",
                        "Options",
                        SchemeKind::Options,
                    ),
                    (
                        right,
                        "online-setting-weapons",
                        "Weapons",
                        SchemeKind::Weapons,
                    ),
                ] {
                    let scheme = self.modern_scheme_label(kind);
                    if link_row(kit, Id::new(id), cell(column, 5), label, &scheme, enabled) {
                        acts.push(Act::EditSetup);
                    }
                }
                let wins = small_stepper(
                    kit,
                    Id::new("online-setting-victories"),
                    wide(6),
                    if settings.series_fixed {
                        "Victories required (fixed until the series ends)"
                    } else {
                        "Victories required"
                    },
                    &settings.victories.to_string(),
                    enabled && !settings.series_fixed,
                );
                if wins != 0 {
                    staged.victories = (i32::from(settings.victories) + wins).clamp(
                        i32::from(w2_net::MIN_VICTORIES),
                        i32::from(w2_net::MAX_VICTORIES),
                    ) as u8;
                    if staged.victories == settings.victories {
                        kit.cue(Cue::Denied);
                    }
                }
                if staged != *settings && enabled {
                    acts.push(Act::Stage(staged));
                }
            }
            None => {
                let name = self
                    .menu
                    .online
                    .joined
                    .clone()
                    .unwrap_or_else(|| lobby.game_name.clone());
                info_row(kit, wide(0), "Game name", &name);
                let policy = lobby.policy;
                info_row(
                    kit,
                    cell(left, 1),
                    "Teams per player",
                    &policy.map_or_else(|| "—".to_owned(), |p| p.teams_per_player.to_string()),
                );
                info_row(
                    kit,
                    cell(right, 1),
                    "Password",
                    match policy {
                        Some(policy) if policy.protected => "On",
                        Some(_) => "Off",
                        None => "—",
                    },
                );
                info_row(kit, cell(left, 2), "Worms per team", &worms);
                info_row(kit, cell(right, 2), "Turn time", &turn);
                info_row(kit, cell(left, 3), "Round time", &round);
                info_row(kit, cell(right, 3), "Starting energy", &energy);
                info_row(
                    kit,
                    wide(4),
                    "Victories required",
                    &policy.map_or_else(|| "—".to_owned(), |p| p.victories.to_string()),
                );
            }
        }
    }

    /// A settings row holding a text field: caption left, field right.
    /// Returns whether the text changed.
    fn lobby_text_row(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        id: Id,
        (label, hint): (&str, &str),
        text: Text,
        limit: usize,
    ) -> bool {
        let rem = kit.rem;
        theme::rounded(
            &kit.painter(),
            rect,
            0.5 * rem,
            Fill::Solid(theme::ink(0.08)),
        );
        theme::text_in(
            &kit.painter(),
            rect.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(0.0, 0.5),
            label,
            0.78 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let field = Rect::from_min_max(
            pos2(rect.left() + 6.5 * rem, rect.top() + 0.2 * rem),
            rect.max - vec2(0.3 * rem, 0.2 * rem),
        );
        let (_, changed) = self.online_field(kit, id, field, text, hint, limit, false);
        changed
    }
}
