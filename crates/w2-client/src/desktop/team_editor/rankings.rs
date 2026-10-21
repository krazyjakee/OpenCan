//! Saved competition history in the normal library and setup. No result
//! mutation, IO, authority, fallback score or separate retained team owner.
use crate::team_library::{TeamCompetitionHistory, TeamLibrary, TeamRankingColumn, display_narrow};
use w2_ui as ui;

//45cd01/46af5e read record+180 (CPU), not any competition score.
//Negative imported words leave the original frame undefined; show no guessed sprite.
pub(in crate::desktop) fn controller_icon(cpu: i32) -> Option<u8> {
    match cpu {
        i32::MIN..=-1 => None,
        0 => Some(0),
        1..=33 => Some(1),
        34..=66 => Some(2),
        _ => Some(3),
    }
}
//46ba9a: only an unplayed zero becomes a dot. Signed imported nonzero values survive.
pub(in crate::desktop) fn history_text(value: i32, played: i32) -> String {
    if value == 0 && played == 0 {
        ".".to_owned()
    } else {
        value.to_string()
    }
}

pub(in crate::desktop) fn cells(
    ui: &mut ui::Ui,
    name: &str,
    history: TeamCompetitionHistory,
    width: f32,
) {
    for (column, value) in TeamRankingColumn::ALL[1..].iter().zip(history.columns()) {
        let text = history_text(value, history.played);
        let response = ui.add_sized([width, 16.0], ui::Label::new(&text));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label(format!("Saved team {name}: {}", column.label()));
            node.set_value(text.clone());
            node.set_description("Read-only imported or saved ordinary team history. Match counters are credited only by an accepted persistent result transaction.");
        });
    }
}

fn detail_cells(ui: &mut ui::Ui, name: &str, history: TeamCompetitionHistory) {
    for (column, value) in history.details() {
        let label = ui.label(format!("{column}: {value}"));
        ui.ctx().accesskit_node_builder(label.id, |node| {
            node.set_label(format!("Saved team {name}: {column}"));
            node.set_value(value.to_string());
        });
    }
}

///45d48d/45d6d5's152 detail page. Values come from the same immutable
///competition projection; no statistics are derived by the renderer.
pub(super) fn draw_details(
    ui: &mut ui::Ui,
    team: &crate::team_library::LibraryTeam,
    menu: &crate::desktop::frontend_ui::MenuPanel,
) {
    use crate::desktop::frontend_ui::controls;
    let record = team.record();
    let name = display_narrow(record.team_name().unwrap_or(record.team_name_window()));
    let history = team.competition_history();
    let Some(texture) = menu.original_texture(231) else {
        ui.label("Original statistics artwork unavailable. Saved values remain readable.");
        ui.heading(&name);
        detail_cells(ui, &name, history);
        return;
    };
    use crate::desktop::frontend_ui::dialog_geometry::Layout;
    let supplied = menu.original_template(152).is_some();
    let size = if supplied {
        Layout::new(menu, 152, ui::Pos2::ZERO).size([310, 190])
    } else {
        ui::vec2(465.0, 304.0)
    };
    ui::ScrollArea::both()
        .id_salt(("statistics152", team.id()))
        .show(ui, |ui| {
            let (canvas, _) = ui.allocate_exact_size(size, ui::Sense::hover());
            //45c05a(0,20) crops the background, not a20px font request.
            ui.painter().image(
                texture.id(),
                canvas,
                ui::Rect::from_min_max(ui::pos2(0.0, 20.0 / 360.0), ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
            let layout = Layout::new(menu, 152, canvas.min);
            // Older data-only imports keep their published fallback canvas.
            // Supplied templates use the checked shared dialog-unit baseline.
            let fallback = |[x, y, width, height]: [i32; 4]| {
                ui::Rect::from_min_size(
                    canvas.min + ui::vec2(x as f32 * 1.5, y as f32 * 1.6),
                    ui::vec2(width as f32 * 1.5, height as f32 * 1.6),
                )
            };
            let control = |id, units| {
                if supplied { layout.control(id, units) } else { fallback(units) }
            };
            let item = |index, units| {
                if supplied { layout.item(index, units) } else { fallback(units) }
            };
            controls::at(ui, canvas, "statistics152-body", |ui| {
                layout.apply_font(ui);
                let mut heading = controls::font_roles::setup_heading_font_id();
                heading.size = 18.0;
                if supplied { heading = controls::font_roles::current(ui); }
                controls::centred_label_with_font(ui, control(1043, [3, 5, 303, 19]), &name, heading);
                let fields = [
                    (21, "Played", history.played, 1045, 1044, 5, 71, 29),
                    (23, "Won", history.won, 1046, 1053, 5, 71, 37),
                    (22, "Lost", history.lost, 1047, 1054, 5, 71, 45),
                    (24, "Drew", history.drawn, 1048, 1055, 5, 71, 53),
                    (27, "Kills", history.kills, 1049, 1056, 109, 183, 29),
                    (28, "Killed", history.killed, 1050, 1057, 109, 183, 37),
                    (29, "Difference", history.difference, 1051, 1058, 109, 183, 45),
                    (30, "Points", history.points, 1052, 1059, 109, 183, 53),
                ];
                for (index, (string, label, value, label_id, value_id, label_x, value_x, y)) in fields.into_iter().enumerate() {
                    let caption = menu.original_string(string).unwrap_or(label);
                    let label_width = if supplied && label_x == 109 {61} else {53};
                    controls::label(ui, control(label_id, [label_x, y, label_width, 8]), caption);
                    controls::label(ui, item(2 + index, [value_x - 7, y, 8, 8]), ":");
                    let value = value.to_string();
                    let response = controls::label(ui, control(value_id, [value_x, y, 29, 8]), &value);
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_label(format!("Saved team {name}: {caption}"));
                        node.set_value(value.clone());
                        node.set_description(
                            "Read-only saved team statistic; the complete signed value is retained.",
                        );
                    });
                }
                controls::label(ui, control(1060, [5, 62, 53, 8]), "Speech");
                controls::label(ui, item(43, [64, 62, 8, 8]), ":");
                let bank = display_narrow(record.speech_bank().unwrap_or(record.speech_bank_window()));
                let speech = controls::label(ui, control(1061, [71, 62, 71, 8]), &bank);
                ui.ctx().accesskit_node_builder(speech.id, |node| {
                    node.set_label(format!("Saved team {name}: Speech"));
                    node.set_value(bank.clone());
                });
                controls::group(
                    ui,
                    control(1041, [3, 76, 303, 113]),
                    menu.original_string(37).unwrap_or("Worm details"),
                );
                for index in 0..8 {
                    let number_y = 89 + index as i32 * 12;
                    let y = if index == 0 {90} else {number_y};
                    controls::label(ui, item(26 + index, [9, number_y, 8, 8]), format!("{}.", index + 1));
                    let worm = record.worm_name(index).unwrap_or_else(|_| {
                        record.worm_name_window(index).expect("eight checked worm windows")
                    });
                    let text = display_narrow(worm);
                    let response = controls::label(ui, control(1007 + index as u32, [23, y, 82, 8]), &text);
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_label(format!("Saved team {name}: Worm {}", index + 1));
                        node.set_value(text.clone());
                    });
                }
                layout.finish(ui);
            });
        });
}

pub(super) fn draw_library(
    ui: &mut ui::Ui,
    library: &TeamLibrary,
    menu: &crate::desktop::frontend_ui::MenuPanel,
) {
    let header = ui::CollapsingHeader::new("Team rankings").id_salt("team133-rankings").show(ui, |ui| {
        let id = ui.id().with("ranking-column");
        let mut column = ui.ctx().data_mut(|data| data.get_temp::<TeamRankingColumn>(id)).unwrap_or(TeamRankingColumn::Name);
        let label = ui.label("Sort team rankings by");
        let response = ui::ComboBox::from_id_salt("ranking-column-choice").selected_text(column.label()).show_ui(ui, |ui| {
            for choice in TeamRankingColumn::ALL { ui.selectable_value(&mut column, choice, choice.label()); }
        }).response.labelled_by(label.id);
        super::scroll_focused(&response);
        ui.ctx().data_mut(|data| data.insert_temp(id, column));
        ui::ScrollArea::horizontal().id_salt("team133-ranking-scroll").show(ui, |ui| {
            ui.horizontal(|ui| {
                let name = ui.add_sized([139.0, 16.0], ui::Label::new("Team name"));
                //45cc18's resource45 is a list explanation, not a short
                //column title. Preserve it as semantic/hover help in the
                //portable multi-column list while retaining its clear heading.
                crate::desktop::frontend_ui::controls::resource_hint(ui, &name, menu.original_string(45));
                for choice in &TeamRankingColumn::ALL[1..] { ui.add_sized([64.0, 16.0], ui::Label::new(choice.label())); }
            });
            for team in library.ranked_teams(column) {
                let record = team.record();
                let name = display_narrow(record.team_name().unwrap_or(record.team_name_window()));
                ui.push_id(team.id(), |ui| ui.horizontal(|ui| {
                    let (area,_) = ui.allocate_exact_size(ui::vec2(32.0,16.0),ui::Sense::hover());
                    let cpu = record.cpu_raw();
                    if let Some(texture) = menu.original_icon_texture(244)
                        && let Some(frame) = controller_icon(cpu)
                    {
                        let left = f32::from(frame)/5.0;
                        ui.painter().image(texture.id(),area,ui::Rect::from_min_max(ui::pos2(left,0.0),ui::pos2(left+0.2,1.0)),ui::Color32::WHITE);
                    }
                    let label = ui.add_sized([(107.0-ui.spacing().item_spacing.x).max(1.0), 16.0], ui::Label::new(&name));
                    ui.ctx().accesskit_node_builder(label.id,|node| node.set_description(if cpu < 0 {
                        "Unsupported negative computer difficulty; the stored word is retained and no icon is inferred.".to_owned()
                    } else if cpu == 0 { "Human-controlled team.".to_owned() } else { format!("Computer-controlled team, difficulty {cpu}.") }));
                    cells(ui, &name, team.competition_history(), 64.0);
                }));
            }
        });
        ui.small("Imported history is preserved. Sorting never changes match selections or saved pool order.");
    });
    super::scroll_focused(&header.header_response);
}
