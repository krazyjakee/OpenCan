//! The joiner's view of the host's Setup on 205: the host's options,
//! weapon table and landscape, with the values that changed since the
//! previous Setup the host sent highlighted.
//!
//! frontend.exe 0x43ad05/0x43ae53 switch the join page's tabs (frontend
//! sound event 9); 0x43bc26 fills the option and weapon lists with captions
//! and values; 0x43c851/0x43d5e2 compare a received options block with the
//! stored one and mark the changed entries; 0x43d343 rebuilds the chosen
//! weapon's property list marking differences; 0x43e453 shows the received
//! landscape's name and description. The views only read the received
//! payload: nothing here touches the joiner's own libraries or Setup.
//!
//! Captions follow the scheme editor: original strings 4900+ (weapon names)
//! and each weapon control's label string when the user's frontend data is
//! imported, otherwise the editor's own names. The changed-row colours are a
//! port choice; assistive technology reads each row as name and value, with
//! the description "changed".
use super::own_teams::JoinerTab;
use super::*;
use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};
use crate::network_lobby::USER_TERRAIN_PATH;
use crate::option_editor::{OPTION_LABELS, choice_label};
use w2_formats::option_rules::OPTION_CONTROLS;
use w2_formats::schemes::OptionScheme;
use w2_formats::weapon_scheme::{
    WeaponControlDescriptor, WeaponControlField, WeaponControlKind, WeaponRowId, WeaponSchemeWords,
    weapon_controls,
};

/// The accessible description of a highlighted row.
const CHANGED: &str = "changed";
const CHANGED_INK: ui::Color32 = ui::Color32::from_rgb(192, 0, 0);
const CHANGED_FILL: ui::Color32 = ui::Color32::from_rgb(255, 255, 192);

/// The host's Setup as this joiner last received it, and the one before it.
#[derive(Debug, Default)]
pub(crate) struct JoinerView {
    current: Option<NetworkSetup>,
    previous: Option<NetworkSetup>,
    /// The weapon whose settings are listed.
    weapon: usize,
    network: Option<(u32, w2_net::lobby::RoomPolicy)>,
    network_before: Option<w2_net::lobby::RoomPolicy>,
    pub(super) preview: Option<([u8; 32], Arc<ui::ColorImage>)>,
    preview_texture: Option<([u8; 32], ui::TextureHandle)>,
    preview_source: Option<Arc<NativeDirectory>>,
}

impl JoinerView {
    fn observe_policy(&mut self, revision: u32, policy: w2_net::lobby::RoomPolicy) {
        if self.network != Some((revision, policy)) {
            self.network_before = self.network.replace((revision, policy)).map(|(_, old)| old);
        }
    }
    /// A Setup arrived from the host: it becomes current and the one it
    /// replaces is kept, so values that differ are marked. A Setup with the
    /// same values clears every mark.
    pub(crate) fn received(&mut self, setup: &NetworkSetup) {
        self.previous = self.current.replace(setup.clone());
        self.preview = None;
        self.preview_texture = None;
    }

    /// Record the guest's current Setup if it is not the one already shown.
    /// The guest replaces its Setup only when the host's digest changes, so
    /// a new value here is a new arrival.
    pub(crate) fn observe(&mut self, setup: &NetworkSetup) -> bool {
        if self.current.as_ref() == Some(setup) {
            return false;
        }
        self.received(setup);
        true
    }

    /// Forget both snapshots (a new connection).
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}

/// One read-only row: a caption, its value and whether it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ValueRow {
    name: String,
    value: String,
    changed: bool,
}

/// The five report rows populated by43bc26 for205/control1201. Read only
/// authenticated roster/setup values; the portable protocol does not transmit
/// the host's staged Teams Allowed limit. Victories Required is the host's
/// confirmed series target (#33).
fn network_rows(
    current: &NetworkSetup,
    previous: Option<&NetworkSetup>,
    policy: w2_net::lobby::RoomPolicy,
    before: Option<w2_net::lobby::RoomPolicy>,
    names: &dyn Fn(u16) -> Option<String>,
) -> Vec<ValueRow> {
    fn worms(setup: &NetworkSetup) -> String {
        let counts: Vec<_> = setup.choices[..6]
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
    let counts = worms(current);
    [
        (
            126,
            "Teams Allowed",
            "Not shared by this host".to_owned(),
            false,
        ),
        (
            127,
            "Teams Per Player",
            policy.teams_per_player.to_string(),
            before.is_some_and(|old| old.teams_per_player != policy.teams_per_player),
        ),
        (
            43,
            "Worms Per Team",
            counts.clone(),
            previous.is_some_and(|old| worms(old) != counts),
        ),
        (
            44,
            "Victories Required",
            policy.victories.to_string(),
            before.is_some_and(|old| old.victories != policy.victories),
        ),
        (
            128,
            "Password",
            if policy.protected { "On" } else { "Off" }.to_owned(),
            before.is_some_and(|old| old.protected != policy.protected),
        ),
    ]
    .into_iter()
    .map(|(id, fallback, value, changed)| ValueRow {
        name: names(id).unwrap_or_else(|| fallback.to_owned()),
        value,
        changed,
    })
    .collect()
}

/// The received landscape as 0x43e453 shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LandscapeView {
    name: String,
    description: Option<String>,
    changed: bool,
}

fn parsed_options(setup: &NetworkSetup) -> Option<OptionScheme<'_>> {
    OptionScheme::parse(setup.options.as_deref()?).ok()
}

fn parsed_weapons(setup: &NetworkSetup) -> Option<WeaponSchemeWords<'_>> {
    WeaponSchemeWords::parse(setup.weapons.as_deref()?).ok()
}

/// An option word as the scheme editor presents it: the dropdown captions
/// of words 8 and 19, the hazard choice of word 31, On/Off for two-state
/// words, otherwise the stored number. Outside-domain values stay visible.
fn option_text(word: usize, value: i32) -> String {
    if word == 31 {
        return match value {
            0 => "Mines".to_owned(),
            1 => "Oil drums".to_owned(),
            other => format!("{other} (custom)"),
        };
    }
    if matches!(word, 8 | 19) {
        return choice_label(word, value)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{value} (custom)"));
    }
    let toggle = OPTION_CONTROLS
        .get(word)
        .is_some_and(|control| control.minimum == 0 && control.maximum == 1);
    match value {
        0 if toggle => "Off".to_owned(),
        1 if toggle => "On".to_owned(),
        other => other.to_string(),
    }
}

fn option_value(options: Option<&OptionScheme<'_>>, word: usize) -> Option<String> {
    let raw = options?.raw_word_at(word)?;
    Some(option_text(word, raw as i32))
}

/// The host's option words, marked where they differ from `previous`.
/// Without a previous Setup nothing is marked.
fn option_rows(current: &NetworkSetup, previous: Option<&NetworkSetup>) -> Vec<ValueRow> {
    let now = parsed_options(current);
    let before = previous.map(parsed_options);
    OPTION_CONTROLS
        .iter()
        .filter_map(|control| {
            let value = option_value(now.as_ref(), control.word)?;
            let changed = before.as_ref().is_some_and(|before| {
                option_value(before.as_ref(), control.word).as_ref() != Some(&value)
            });
            Some(ValueRow {
                name: OPTION_LABELS[control.word].to_owned(),
                value,
                changed,
            })
        })
        .collect()
}

/// The controls a weapon's original page shows: those present in its
/// template, or every recorded control when the template is not imported.
fn row_controls(
    template: Option<&crate::frontend_menu::DialogTemplate>,
) -> Vec<WeaponControlDescriptor> {
    let mut controls: Vec<_> = weapon_controls()
        .filter(|control| {
            template
                .is_none_or(|template| template.controls.contains_key(&u32::from(control.base_id)))
        })
        .collect();
    controls.sort_by_key(|control| control.word.index());
    controls
}

fn weapon_name(row: WeaponRowId, names: &dyn Fn(u16) -> Option<String>) -> String {
    names(4900 + row.index() as u16).unwrap_or_else(|| {
        w2_formats::game_weapon_dispatch::GameWeaponId::from_wep_row(row)
            .metadata()
            .long_label
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Weapon {}", row.index() + 1))
    })
}

fn field_name(control: WeaponControlDescriptor, names: &dyn Fn(u16) -> Option<String>) -> String {
    names(control.base_id).unwrap_or_else(|| {
        let label = crate::desktop::weapon_setting_label(control.field);
        if control.field == WeaponControlField::UnknownCheckbox {
            format!("{label} (word {})", control.word.index())
        } else {
            label.to_owned()
        }
    })
}

/// A stored weapon word: sliders as signed numbers, checkboxes as On/Off,
/// and unsupported checkbox bits in hexadecimal, never coerced.
fn weapon_value(control: WeaponControlDescriptor, raw: u32) -> String {
    match control.kind {
        WeaponControlKind::Slider => (raw as i32).to_string(),
        WeaponControlKind::Checkbox => match raw {
            0 => "Off".to_owned(),
            1 => "On".to_owned(),
            other => format!("{other:#010x}"),
        },
    }
}

fn field_changed(
    now: Option<WeaponSchemeWords<'_>>,
    before: Option<Option<WeaponSchemeWords<'_>>>,
    row: WeaponRowId,
    control: WeaponControlDescriptor,
) -> bool {
    before.is_some_and(|before| {
        before.map(|words| words.word(row, control.word))
            != now.map(|words| words.word(row, control.word))
    })
}

/// Every weapon by name, marked when one of its shown settings changed.
fn weapon_rows(
    current: &NetworkSetup,
    previous: Option<&NetworkSetup>,
    controls: &dyn Fn(WeaponRowId) -> Vec<WeaponControlDescriptor>,
    names: &dyn Fn(u16) -> Option<String>,
) -> Vec<ValueRow> {
    let now = parsed_weapons(current);
    let before = previous.map(parsed_weapons);
    WeaponRowId::iter()
        .map(|row| ValueRow {
            name: weapon_name(row, names),
            value: String::new(),
            changed: controls(row)
                .into_iter()
                .any(|control| field_changed(now, before, row, control)),
        })
        .collect()
}

/// One weapon's settings (0x43d343), marked where they changed.
fn weapon_fields(
    current: &NetworkSetup,
    previous: Option<&NetworkSetup>,
    row: WeaponRowId,
    controls: &[WeaponControlDescriptor],
    names: &dyn Fn(u16) -> Option<String>,
) -> Vec<ValueRow> {
    let Some(now) = parsed_weapons(current) else {
        return Vec::new();
    };
    let before = previous.map(parsed_weapons);
    controls
        .iter()
        .map(|control| ValueRow {
            name: field_name(*control, names),
            value: weapon_value(*control, now.word(row, control.word)),
            changed: field_changed(Some(now), before, row, *control),
        })
        .collect()
}

fn last_component(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The landscape's name: the shared file's name, or the editor terrain.
/// Only an editor terrain carries a description (its rebuild recipe).
fn landscape(current: &NetworkSetup, previous: Option<&NetworkSetup>) -> LandscapeView {
    let (name, description) = match &current.terrain {
        Some(recipe) if current.landscape.path == USER_TERRAIN_PATH => {
            let settings = &recipe.settings;
            let theme = last_component(&settings.theme);
            let water = last_component(&settings.water);
            let description = if recipe.drawing.is_some() {
                format!("Drawn in the terrain editor with the {theme} theme and {water} water.")
            } else {
                let kind = match settings.kind {
                    w2_terrain::TerrainKind::Open => "open",
                    w2_terrain::TerrainKind::Cavern => "cavern",
                };
                format!(
                    "Generated in the terrain editor: {kind} landscape, shape {}, with the {theme} \
                     theme and {water} water.",
                    settings.shape_seed
                )
            };
            ("Terrain editor landscape".to_owned(), Some(description))
        }
        _ => (last_component(&current.landscape.path).to_owned(), None),
    };
    LandscapeView {
        name,
        description,
        changed: previous.is_some_and(|previous| {
            previous.landscape != current.landscape || previous.terrain != current.terrain
        }),
    }
}

/// A list row reading `name … value`, highlighted when changed.
fn value_row(
    ui: &mut ui::Ui,
    row: &ValueRow,
    selected: bool,
    cell: Option<(&ui::TextureHandle, ui::Rect, ui::Vec2)>,
) -> ui::Response {
    let (id, rect) = ui.allocate_space(ui::vec2(
        ui.available_width(),
        cell.map_or(13.0, |(_, _, size)| size.y),
    ));
    let response = ui.interact(rect, id, ui::Sense::click());
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let selection = controls::classic_selection(ui);
    if selected {
        painter.rect_filled(rect, 0.0, selection.bg_fill);
    } else if row.changed {
        painter.rect_filled(rect, 0.0, CHANGED_FILL);
    }
    let ink = if selected {
        selection.stroke.color
    } else if row.changed {
        CHANGED_INK
    } else {
        ui::Color32::BLACK
    };
    let mut text_left = rect.left() + 2.0;
    if let Some((texture, uv, size)) = cell {
        painter.image(
            texture.id(),
            ui::Rect::from_min_size(ui::pos2(text_left, rect.top()), size),
            uv,
            ui::Color32::WHITE,
        );
        text_left += size.x + 2.0;
    }
    let font = controls::font_roles::current(ui);
    painter.text(
        ui::pos2(text_left, rect.center().y),
        ui::Align2::LEFT_CENTER,
        &row.name,
        font.clone(),
        ink,
    );
    if !row.value.is_empty() {
        painter.text(
            ui::pos2(rect.right() - 4.0, rect.center().y),
            ui::Align2::RIGHT_CENTER,
            &row.value,
            font,
            ink,
        );
    }
    response.widget_info(|| controls::selected_info(&row.name, &response, selected));
    controls::selection_semantics(ui, &response, selected, false);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(row.name.as_str());
        if row.value.is_empty() {
            node.clear_value();
        } else {
            node.set_value(row.value.as_str());
        }
        if row.changed {
            node.set_description(CHANGED);
        } else {
            node.clear_description();
        }
    });
    controls::selection_focus(ui, &response, selected);
    let hover = match (row.value.is_empty(), row.changed) {
        (true, false) => row.name.clone(),
        (true, true) => format!("{} ({CHANGED})", row.name),
        (false, false) => format!("{}: {}", row.name, row.value),
        (false, true) => format!("{}: {} ({CHANGED})", row.name, row.value),
    };
    controls::footer_hint(ui, &response, Some(&hover));
    response.on_hover_text(hover)
}

/// A bordered, keyboard-navigable list of value rows; returns the row
/// clicked or reached with the arrow keys.
fn value_list(
    ui: &mut ui::Ui,
    panel: &crate::desktop::frontend_ui::MenuPanel,
    rect: ui::Rect,
    salt: &str,
    label: &str,
    rows: &[ValueRow],
    selected: Option<usize>,
) -> (Option<usize>, Option<u32>) {
    controls::bevel(ui.painter(), rect, true, Some(ui::Color32::WHITE));
    let mut chosen = None;
    let mut cue = None;
    controls::at(ui, rect.shrink(2.0), salt, |ui| {
        ui::ScrollArea::vertical()
            .id_salt(salt)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut responses = Vec::with_capacity(rows.len());
                for (index, row) in rows.iter().enumerate() {
                    let active = selected == Some(index);
                    //449dd6: selected1→9, changed2→10, ordinary0→17.
                    let cell = panel.original_image_cell(
                        crate::frontend_menu::image_lists::List::Small,
                        if active {
                            9
                        } else if row.changed {
                            10
                        } else {
                            17
                        },
                    );
                    let response = value_row(ui, row, active, cell);
                    cue = cue.or_else(|| pages::row_cue(ui, &response, pages::ListKind::Report));
                    if response.clicked() {
                        chosen = Some(index);
                    }
                    responses.push(response);
                }
                if let Some(index) = controls::list_navigation(ui, &responses) {
                    chosen = Some(index);
                    cue = Some(25);
                }
                controls::list_semantics(ui, label, &responses, false);
            });
    });
    (chosen, cue)
}

/// A bordered box holding one status line.
fn message(ui: &mut ui::Ui, rect: ui::Rect, salt: &str, text: &str) {
    controls::bevel(ui.painter(), rect, true, Some(ui::Color32::WHITE));
    controls::at(ui, rect.shrink(2.0), salt, |ui| {
        controls::status(ui, text);
    });
}

impl DesktopShell {
    ///4188b0/418951/4189cb: the received controller exists independently of
    ///the pixel worker. Never borrow the joiner's own selected landscape.
    pub(super) fn read_only_network_landscape(
        &mut self,
        ui: &mut ui::Ui,
        area: ui::Rect,
        current: Option<&NetworkSetup>,
    ) {
        let same_source = match (&self.source, &self.multiplayer.joiner_view.preview_source) {
            (Some(source), Some(previous)) => Arc::ptr_eq(source, previous),
            (None, None) => true,
            _ => false,
        };
        if !same_source {
            let received = &mut self.multiplayer.joiner_view;
            received.preview = None;
            received.preview_texture = None;
            received.preview_source = self.source.clone();
            //A preparation from another chosen data owner cannot validate or
            //paint this owner's resources, even when the offer is unchanged.
            self.multiplayer.checking = None;
            self.multiplayer.verified = None;
        }
        let digest = current.and_then(|setup| setup.digest().ok());
        if let (Some(setup), Some(key)) = (current, digest) {
            //Reuse the checked asynchronous preparation for both host and
            //guest thumbnails, without touching either player's local Setup.
            self.check_host_setup(key, setup);
        }
        let received = &mut self.multiplayer.joiner_view;
        if let Some((key, pixels)) = &received.preview
            && Some(*key) == digest
            && received
                .preview_texture
                .as_ref()
                .is_none_or(|(shown, _)| shown != key)
        {
            received.preview_texture = Some((
                *key,
                ui.ctx().load_texture(
                    "received-network-landscape",
                    Arc::clone(pixels),
                    ui::TextureOptions::NEAREST,
                ),
            ));
        }
        controls::bevel(ui.painter(), area, true, Some(ui::Color32::BLACK));
        if let Some((key, texture)) = &received.preview_texture
            && Some(*key) == digest
        {
            ui.painter().image(
                texture.id(),
                area.shrink(3.0),
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        }
        let response = ui.interact(
            area,
            ui.id().with("received-landscape-preview"),
            ui::Sense::hover(),
        );
        response.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Image, true, "Host landscape preview")
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.remove_action(ui::accesskit::Action::Focus);
            node.remove_action(ui::accesskit::Action::Click);
        });
        controls::landscape_controller_hint(ui, &response, &self.menu_panel, current.is_some());
    }

    /// Keep the received Setup snapshots current; a joiner the host has not
    /// admitted yet starts afresh.
    pub(super) fn observe_host_setup(&mut self) {
        let (roster, setup) = match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Guest(guest))
            | Phase::Starting {
                lobby: Lobby::Guest(guest),
                ..
            } => (
                guest
                    .roster()
                    .map(|roster| (roster.revision, roster.policy)),
                guest.setup(),
            ),
            _ => return,
        };
        if let Some((revision, policy)) = roster {
            self.multiplayer
                .joiner_view
                .observe_policy(revision, policy);
            if let Some(setup) = setup {
                self.multiplayer.joiner_view.observe(setup);
            }
        } else {
            self.multiplayer.joiner_view.reset();
        }
    }

    /// 205's Options, Weapons and Landscape tabs in the lower tab area.
    /// Returns whether one of them is shown.
    pub(super) fn joiner_host_view(&mut self, ui: &mut ui::Ui, layout: &Layout) -> bool {
        let tab = self.multiplayer.joiner_tab;
        if !matches!(
            tab,
            JoinerTab::Options | JoinerTab::Weapons | JoinerTab::Landscape | JoinerTab::Network
        ) {
            return false;
        }
        let area = layout.control(
            if tab == JoinerTab::Options {
                1210
            } else {
                1201
            },
            [10, 148, 276, 55],
        );
        let snapshot = self.multiplayer.joiner_view.current.clone();
        let Some(current) = snapshot.as_ref() else {
            if tab == JoinerTab::Landscape {
                self.read_only_network_landscape(
                    ui,
                    layout.control(1207, [291, 148, 116, 55]),
                    None,
                );
            }
            message(
                ui,
                area,
                "multiplayer-host-setup",
                "Waiting for the host's Setup…",
            );
            return true;
        };
        let previous = self.multiplayer.joiner_view.previous.as_ref();
        let names = |id: u16| self.menu_panel.original_string(id).map(str::to_owned);
        let mut cue = None;
        match tab {
            JoinerTab::Network => {
                if let Some((_, policy)) = self.multiplayer.joiner_view.network {
                    let rows = network_rows(
                        current,
                        previous,
                        policy,
                        self.multiplayer.joiner_view.network_before,
                        &names,
                    );
                    cue = layout
                        .capture(ui, 1201, |ui| {
                            value_list(
                                ui,
                                &self.menu_panel,
                                area,
                                "multiplayer-host-network",
                                "Host network settings",
                                &rows,
                                None,
                            )
                        })
                        .1;
                }
            }
            JoinerTab::Options => {
                let rows = option_rows(current, previous);
                if rows.is_empty() {
                    message(
                        ui,
                        area,
                        "multiplayer-host-options",
                        "The host plays with the game's default options.",
                    );
                } else {
                    cue = layout
                        .capture(ui, 1210, |ui| {
                            value_list(
                                ui,
                                &self.menu_panel,
                                area,
                                "multiplayer-host-options",
                                "Host options",
                                &rows,
                                None,
                            )
                        })
                        .1;
                }
            }
            JoinerTab::Weapons => {
                if parsed_weapons(current).is_none() {
                    message(
                        ui,
                        area,
                        "multiplayer-host-weapons",
                        "The host plays with the game's default weapons.",
                    );
                    return true;
                }
                let controls_for = |row: WeaponRowId| {
                    row_controls(self.menu_panel.original_template(4900 + row.index() as u16))
                };
                let list = weapon_rows(current, previous, &controls_for, &names);
                let selected = self.multiplayer.joiner_view.weapon.min(list.len() - 1);
                let row = WeaponRowId::new(selected).expect("a listed weapon row");
                let fields = weapon_fields(current, previous, row, &controls_for(row), &names);
                let settings = format!("{} settings", list[selected].name);
                let (chosen, list_cue) = layout.capture(ui, 1208, |ui| {
                    value_list(
                        ui,
                        &self.menu_panel,
                        layout.control(1208, [10, 148, 182, 55]),
                        "multiplayer-host-weapons",
                        "Host weapons",
                        &list,
                        Some(selected),
                    )
                });
                let (_, fields_cue) = layout.capture(ui, 1209, |ui| {
                    value_list(
                        ui,
                        &self.menu_panel,
                        layout.control(1209, [195, 148, 212, 55]),
                        "multiplayer-host-weapon-settings",
                        &settings,
                        &fields,
                        None,
                    )
                });
                cue = list_cue.or(fields_cue);
                if let Some(index) = chosen {
                    self.multiplayer.joiner_view.weapon = index;
                }
            }
            JoinerTab::Landscape => {
                let view = landscape(current, previous);
                // 439789 binds the object at +2c88 to control 1121; 439b67
                // assigns bitmap 230 to all four faces. Its template rectangle
                // is [62,148,345,55], beside Eyes, rather than the full tab body.
                //43ad05 shows1207 with the landscape tab. Its original
                //read-only preview occupies the right part of1121's face;
                //keep description ink to the remaining left portion.
                let face = layout.control(1121, [62, 148, 345, 55]);
                let preview = layout.control(1207, [291, 148, 116, 55]);
                let area = ui::Rect::from_min_max(
                    face.min,
                    ui::pos2(preview.left().max(face.left()), face.bottom()),
                );
                if let Some(backdrop) = self.menu_panel.original_texture(230) {
                    ui.painter().image(
                        backdrop.id(),
                        face,
                        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                        ui::Color32::WHITE,
                    );
                } else {
                    controls::bevel(ui.painter(), area, true, Some(ui::Color32::WHITE));
                }
                layout.capture(ui, 1121, |ui| {
                    controls::at(ui, area.shrink(2.0), "multiplayer-host-landscape", |ui| {
                        value_row(
                            ui,
                            &ValueRow {
                                name: "Landscape".to_owned(),
                                value: view.name.clone(),
                                changed: view.changed,
                            },
                            false,
                            None,
                        );
                        if let Some(description) = &view.description {
                            let ink = if view.changed {
                                CHANGED_INK
                            } else {
                                ui::Color32::BLACK
                            };
                            let response = ui.add(
                                ui::Label::new(ui::RichText::new(description).color(ink)).wrap(),
                            );
                            ui.ctx().accesskit_node_builder(response.id, |node| {
                                node.set_label("Landscape description");
                                node.set_value(description.as_str());
                                if view.changed {
                                    node.set_description(CHANGED);
                                } else {
                                    node.clear_description();
                                }
                            });
                        }
                    })
                });
            }
            JoinerTab::Teams | JoinerTab::Yours => unreachable!("checked above"),
        }
        if tab == JoinerTab::Landscape {
            self.read_only_network_landscape(
                ui,
                layout.control(1207, [291, 148, 116, 55]),
                Some(current),
            );
        }
        if let Some(event) = cue {
            self.request_frontend_waveform(event);
        }
        true
    }
}
