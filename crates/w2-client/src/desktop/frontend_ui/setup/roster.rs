//! Classic Setup team-pool selection, toggling, editing and sortable team table.

use super::*;

impl DesktopShell {
    // 47a086 uses the separate human count: one CPU is never Missions.
    pub(super) fn original_setup_mission_team_index(&self) -> Option<usize> {
        let mut selected = self
            .shell
            .team_selectors()
            .into_iter()
            .filter(|id| *id >= 0);
        let index = usize::try_from(selected.next()?).ok()?;
        if selected.next().is_some() {
            return None;
        }
        (self
            .shell
            .imported_teams()?
            .pool()
            .record(index)
            .ok()?
            .negated_cpu_low_byte()
            == 0)
            .then_some(index)
    }

    pub(super) fn original_setup_teams(&self) -> Vec<(usize, String, bool, i32)> {
        let selectors = self.shell.team_selectors();
        self.shell
            .imported_teams()
            .map(|pool| {
                pool.pool()
                    .records()
                    .enumerate()
                    .map(|(index, record)| {
                        (
                            index,
                            crate::team_library::display_narrow(
                                record.team_name().unwrap_or(record.team_name_window()),
                            ),
                            selectors.contains(&(index as i32)),
                            record.cpu_raw(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn toggle_original_setup_team(&mut self, index: usize) {
        if self.worker.busy() {
            return;
        }
        if !self
            .shell
            .imported_teams()
            .is_some_and(|pool| index < pool.pool().len())
        {
            self.menu_panel.setup.message = "This team is no longer in the setup pool.".to_owned();
            return;
        }
        let previous = self.shell.team_selectors();
        let counts = self.hotseat_options.worms_per_team;
        let mut selectors = previous;
        if let Some(slot) = selectors.iter().position(|value| *value == index as i32) {
            selectors[slot..].rotate_left(1);
            selectors[5] = -1;
        } else if let Some(slot) = selectors.iter().position(|value| *value == -1) {
            selectors[slot] = index as i32;
        } else {
            self.menu_panel.setup.message =
                "All six team slots are occupied. Remove a team first.".to_owned();
            return;
        }
        match self.shell.select_imported_teams(selectors) {
            Ok(()) => {
                self.team_choices = selectors;
                // Keep per-team choices with the same selected source identity.
                // An explicit add receives the current uniform choice; removal
                // clears unused cells without changing another team's count.
                let registered = selectors.iter().filter(|selector| **selector >= 0).count();
                let maximum = crate::hotseat_match::SupportedMatchOptions::worm_maximum(registered);
                let selected = selectors
                    .into_iter()
                    .filter(|selector| *selector >= 0)
                    .collect::<Vec<_>>();
                self.hotseat_options.worms_per_team = core::array::from_fn(|team| {
                    let Some(selected) = selected.get(team) else {
                        return 0;
                    };
                    previous
                        .iter()
                        .filter(|selector| **selector >= 0)
                        .position(|selector| selector == selected)
                        .map_or(counts[0].clamp(1, maximum), |old| counts[old])
                });
                // Kept counts can exceed the new team count's limit (two
                // teams of eight, then a third: #49). The slider only offers
                // uniform values within it, so fall back to the highest one
                // that still fits every team.
                if registered >= 2 && self.hotseat_options.check_worm_counts(registered).is_err() {
                    let worms = counts[0].clamp(1, maximum);
                    self.hotseat_options.worms_per_team =
                        core::array::from_fn(|team| if team < registered { worms } else { 0 });
                }
                self.menu_panel.setup.message.clear();
            }
            Err(error) => self.menu_panel.setup.message = error,
        }
    }

    pub(super) fn edit_original_setup_team(&mut self, index: Option<usize>) {
        match self.open_original_team_details(index) {
            Ok(()) => {
                self.menu_panel.setup.return_team_focus = Some(index);
                self.menu_panel.setup.pending_team =
                    self.shell.view() == View::Setup && self.worker.busy();
                if self.menu_panel.setup.pending_team {
                    self.menu_panel.setup.message = self.data_message.clone();
                }
            }
            Err(error) => self.menu_panel.setup.message = error,
        }
    }

    pub(super) fn original_setup_team_table(
        &mut self,
        ui: &mut ui::Ui,
        area: ui::Rect,
        help: &mut Option<String>,
    ) {
        let restore =
            self.focus_editor == Some(EditorKind::Teams) && !self.menu_panel.setup.advanced;
        let target =
            self.original_team_return_index()
                .or(self.menu_panel.setup.return_team_focus.flatten());
        if restore {
            self.focus_editor = None;
        }
        // Dialog 149 list 1032 maps to outer [17,228,524,117]. The existing
        // content starts at [22,232], retaining its 5x4 native client gutters.
        let outer =
            ui::Rect::from_min_max(area.min - ui::vec2(5.0, 4.0), area.max + ui::vec2(5.0, 4.0));
        controls::bevel(ui.painter(), outer, true, Some(ui::Color32::WHITE));
        let marker = ui.interact(
            outer,
            ui.id().with("setup169-list-outer"),
            ui::Sense::hover(),
        );
        marker.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Label, true, "Available team table")
        });
        // 46b65b clears the footer over empty list space. Register the
        // surface before its children so a hovered row can supply 31/41.
        controls::resource_hint(ui, &marker, None);
        controls::at(ui, area, "setup-team-library", |ui| {
            ui.spacing_mut().item_spacing = ui::Vec2::ZERO;
            let columns = list_layout::Columns::new(ui, area.width());
            let ranking_id = ui.id().with("original-team-ranking");
            let mut ranking = ui.ctx().data_mut(|data| {
                data.get_temp::<crate::team_library::TeamRankingColumn>(ranking_id)
            });
            let (head, _) =
                ui.allocate_exact_size(ui::vec2(columns.total(), 18.0), ui::Sense::hover());
            for (i, column) in crate::team_library::TeamRankingColumn::ALL
                .into_iter()
                .enumerate()
            {
                let response = list_layout::header(
                    ui,
                    columns.rect(head.min, i, 18.0),
                    column,
                    ranking == Some(column),
                );
                if response.clicked() {
                    ranking = Some(column);
                }
            }
            if let Some(column) = ranking {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(ranking_id, column));
            }
            let mut team_rows = self.original_setup_teams();
            let ranking_pool = self.competition_ranking_pool();
            if let Some(column) = ranking
                && let Some(imported) = &ranking_pool
            {
                let order = column.rank_pool(imported.pool());
                team_rows.sort_by_key(|(index, _, _, _)| {
                    order.iter().position(|physical| physical == index)
                });
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ui::ScrollArea::vertical().max_height(area.height()-18.0).id_salt("team-library-scroll").show(ui, |ui| {
                let (bounds, _) = ui.allocate_exact_size(ui::vec2(columns.total(), 17.0), ui::Sense::hover());
                let create = list_layout::team_row(ui, columns.rect(bounds.min, 0, 17.0), "setup169-create", "Create new team", false, !self.worker.busy(), self.menu_panel.original_icon_texture(244).map(|texture| (texture, 4)));
                if restore && target.is_none() { create.request_focus(); create.scroll_to_me(Some(ui::Align::Center)); }
                create.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, create.enabled(), "Create new team"));
                controls::resource_hint(ui, &create, self.menu_panel.original_string(41));
                if create.clicked() { self.edit_original_setup_team(None); }
                if create.hovered() || create.has_focus() { *help = Some("Create a team using the retained team editor. Cancel leaves the current setup intact.".to_owned()); }
                let mut rows = vec![create];
                for (index, name, selected, cpu) in team_rows {
                    let (bounds, _) = ui.allocate_exact_size(ui::vec2(columns.total(), 17.0), ui::Sense::hover());
                    // 45cd01/46af5e choose 244 by full CPU difficulty word.
                    let icon = self.menu_panel.original_icon_texture(244).and_then(|texture| crate::desktop::team_editor::rankings::controller_icon(cpu).map(|frame| (texture,frame)));
                    let row = list_layout::team_row(ui, columns.rect(bounds.min, 0, 17.0), ("setup169-team", index), &name, selected, !self.worker.busy(), icon);
                    if restore && target == Some(index) { row.request_focus(); row.scroll_to_me(Some(ui::Align::Center)); }
                    controls::selection_focus(ui, &row, selected);
                    if row.clicked() { self.toggle_original_setup_team(index); }
                    if controls::edit_requested(ui, &row) { self.edit_original_setup_team(Some(index)); }
                    let selected = self.shell.team_selectors().contains(&(index as i32));
                    row.widget_info(|| controls::selected_info(&format!("{} team {name}", if selected { "Remove" } else { "Add" }), &row, selected));
                    controls::selection_semantics(ui, &row, selected, false);
                    controls::resource_hint(ui, &row, self.menu_panel.original_string(31));
                    ui.ctx().accesskit_node_builder(row.id, |node| {
                        node.set_description(if cpu < 0 { "Unsupported negative computer difficulty. No original controller icon is inferred; stored value is retained." } else if cpu != 0 { "Computer-controlled team. The original difficulty-band icon is shown when available." } else { "Human-controlled team. The original human controller icon is shown when available." });
                    });
                    if row.hovered() || row.has_focus() { *help = Some(format!("Click {name} to {} it. Right click or F2 edits it. Column headers sort the saved team history.", if selected { "remove" } else { "add" })); }
                    if let Some(record) = ranking_pool.as_ref().and_then(|pool| pool.pool().record(index).ok()) {
                        let history = crate::team_library::TeamCompetitionHistory::from_record(record);
                        list_layout::history_row(ui, bounds.min, &columns, &name, history);
                    }
                    rows.push(row);
                }
                let _ = controls::list_navigation(ui, &rows);
                controls::list_semantics(ui, "Available teams", &rows[1..], true);
            });
        });
    }
}
