//! Dialog131's two-column team form over the retained team-library transaction.

use super::*;
use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};
mod dialog_layout;

fn area(origin: ui::Pos2, x: f32, y: f32, width: f32, height: f32) -> ui::Rect {
    ui::Rect::from_min_size(origin + ui::vec2(x, y), ui::vec2(width, height))
}

/// Native GroupBox bounds include the13px caption band. The shared painter
/// accepts the horizontal BORDER centre, six source pixels below that top.
/// Font advances remain those of the complete checked frontend role.
fn native_group(ui: &mut ui::Ui, rect: ui::Rect, title: &str) {
    controls::group(
        ui,
        ui::Rect::from_min_max(rect.min + ui::vec2(0.0, 6.0), rect.max),
        title,
    );
}

fn input(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    text: &mut String,
    limit: usize,
    enabled: bool,
) -> ui::Response {
    let ink = ui.visuals().text_color();
    controls::at(ui, rect, id, |ui| {
        //The classic child resets its palette. Preserve the caller's timed
        //attention colour inside that child, where TextEdit is actually drawn.
        ui.visuals_mut().override_text_color = Some(ink);
        let previous = text.clone();
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                ui.add_sized(
                    rect.size(),
                    ui::TextEdit::singleline(&mut *text)
                        .char_limit(limit)
                        .desired_width(rect.width()),
                )
            })
            .inner;
        response.widget_info(|| controls::text_info(label, response.enabled(), &previous, text));
        controls::focus(ui, &response);
        response
    })
}

impl DesktopShell {
    pub(in crate::desktop) fn original_team_editor(&mut self, ui: &mut ui::Ui) -> bool {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams)
        ) || self.menu_panel.original_texture(227).is_none()
        {
            return false;
        }
        self.finish_team_storage_error();
        if self.team_panel.bank_picker.is_none() {
            self.install_team_bank_picker(crate::desktop::bank_editor::draw_picker);
        }
        if !self.team_panel.initialized && !self.worker.busy() {
            self.team_panel.initialized = true;
            self.load_team_library();
        }
        if self.team_panel.fields.is_none() {
            self.original_team_library_root(ui);
            return true;
        }
        let from_setup = self.shell.view() == View::Editor(EditorKind::Teams);
        let mut fields = self
            .team_panel
            .fields
            .clone()
            .expect("selected original team form");
        if fields.cpu != 0 {
            self.team_panel.frontend_cpu_difficulty = fields.cpu;
        }
        let busy = self.worker.busy();
        let new_controller = self
            .team_panel
            .selected
            .is_some_and(|id| self.team_panel.editor.controller_kind_editable(id));
        let stored_cpu = self
            .team_panel
            .selected
            .and_then(|id| self.team_panel.editor.library().team(id).ok())
            .map(|team| team.record().cpu_raw())
            .unwrap_or(0);
        //481a84 loads these captions dynamically from the selected string
        //language. Keep the portable transaction owners behind those controls.
        let caption = |id, fallback| {
            self.menu_panel
                .original_string(id)
                .unwrap_or(fallback)
                .to_owned()
        };
        let groups = [
            (1028, caption(33, "Team name")),
            (1030, caption(34, "Worm names")),
            (1029, caption(35, "Control type")),
            (1031, caption(36, "Sound scheme")),
        ];
        let human_caption = caption(14, "Human controlled team.");
        let human_name = self
            .menu_panel
            .original_string(14)
            .unwrap_or("Human")
            .to_owned();
        let computer_caption = caption(15, "Computer controlled team.");
        let computer_name = self
            .menu_panel
            .original_string(15)
            .unwrap_or("Computer")
            .to_owned();
        let cancel_caption = caption(19, "Cancel");
        let delete_caption = caption(48, "Delete team…");
        let accept_caption = caption(
            18,
            if from_setup {
                "Use selected teams in setup"
            } else {
                "Keep team edits"
            },
        );
        let mut apply = false;
        let mut save = false;
        let mut cancel = false;
        ui::CentralPanel::default().frame(ui::Frame::NONE.fill(ui::Color32::BLACK)).show(ui, |ui| {
            let viewport = ui.available_size();
            let baseline = ui::vec2(636.0, 431.0);
            ui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let (space, _) = ui.allocate_exact_size(viewport.max(ui::vec2(636.0,453.0)), ui::Sense::hover());
                // Extra tools do not move or cover the original431px canvas.
                let origin = space.min + ((viewport-baseline).max(ui::Vec2::ZERO)/2.0).floor();
                self.menu_panel.paint_background(ui.painter(), 227, origin);
                let canvas = ui::Rect::from_min_size(origin, baseline);
                controls::at(ui, canvas, "original-team-editor", |ui| {
                    if self.team_panel.frontend_more || self.team_panel.frontend_delete.is_some() || self.team_panel.frontend_reload { ui.disable(); }
                    // Same retained Setup draft beneath the native inset. This
                    // shared painter has no input/selection/worker side effects.
                    self.paint_setup_editor_backdrop(ui,origin);
                    let body = origin + ui::vec2(77.0, 84.0);
                    let layout = Layout::new(&self.menu_panel, 131, body);
                    let dialog = ui::Rect::from_min_size(body, layout.size([321, 173]));
                    let bounds=ui.interact(dialog,ui.id().with("dialog131-bounds"),ui::Sense::hover());
                    bounds.widget_info(||ui::WidgetInfo::labeled(ui::WidgetType::Label,true,"Team details dialog"));
                    ui.ctx().accesskit_node_builder(bounds.id,|node|node.set_description(
                        "Original dialog131 uses supplied template bounds at the retained inset77,84 and pinned6x13 units. Font metrics remain a separate165 gate."));
                    let background = self.menu_panel.original_texture(260);
                    if let Some(background) = background {
                        //481a84 selects260;45c05a(10,30) is a SOURCE crop.
                        //45bbad stretches the remaining bitmap to this client.
                        let source = background.size_vec2();
                        ui.painter().with_clip_rect(dialog).image(background.id(), dialog,
                            ui::Rect::from_min_max(ui::pos2(10.0/source.x,30.0/source.y),ui::pos2(1.0,1.0)),
                            ui::Color32::WHITE);
                    }
                    controls::bevel(ui.painter(), dialog, false, background.is_none().then_some(controls::GRAY));
                    layout.apply_font(ui);
                    for (id,title) in &groups {
                        native_group(ui,layout.control(*id, dialog_layout::units(*id)),title);
                    }
                    // The anonymous native action frame has no invented title.
                    controls::bevel(ui.painter(),layout.control(u32::MAX, dialog_layout::units(u32::MAX)).shrink(1.0),true,None);
                    let enter_from = ui.input(|input| input.key_pressed(ui::Key::Enter)).then(|| ui.memory(|memory| memory.focused())).flatten();
                    let mut name_fields = Vec::with_capacity(9);
                    let team_input = input(ui, layout.control(1006, dialog_layout::units(1006)), "original-team-name",
                        "Team name (up to 16 bytes)", &mut fields.name, 264, !busy);
                    controls::resource_hint(ui, &team_input, self.menu_panel.original_string(if new_controller {5} else {12}));
                    layout.track(1006, &team_input);
                    name_fields.push((team_input.id, !fields.name.is_empty()));
                    let suggest = controls::button(ui, layout.control(1222, dialog_layout::units(1222)), "random-team-name", "?", !busy, false)
                        .on_hover_text("Choose a random team name and eight worm names.");
                    layout.track(1222, &suggest);
                    suggest.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, suggest.enabled(), "Randomize team and worm names"));
                    controls::resource_hint(ui, &suggest, self.menu_panel.original_string(137));
                    if suggest.clicked() && let Err(error) = self.random_original_team_names(&mut fields, None) { self.team_panel.message = error; }
                    for worm in 0..8 {
                        let worm_input = input(ui, layout.control(1007+worm as u32, dialog_layout::units(1007+worm as u32)), ("original-worm-name", worm),
                            &format!("Worm {} name", worm + 1), &mut fields.worms[worm], 80, !busy);
                        controls::resource_hint(ui, &worm_input, self.menu_panel.original_string(4));
                        layout.track(1007+worm as u32, &worm_input);
                        name_fields.push((worm_input.id, !fields.worms[worm].is_empty()));
                        let suggest = controls::button(ui, layout.control(1223+worm as u32, dialog_layout::units(1223+worm as u32)), ("random-worm-name", worm), "?", !busy, false)
                            .on_hover_text("Choose a random name for this worm.");
                        layout.track(1223+worm as u32, &suggest);
                        suggest.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, suggest.enabled(),
                            format!("Randomize worm {} name", worm + 1)));
                        controls::resource_hint(ui, &suggest, self.menu_panel.original_string(136));
                        if suggest.clicked() && let Err(error) = self.random_original_team_names(&mut fields, Some(worm)) { self.team_panel.message = error; }
                    }
                    //48251a checks CString length, then advances/selects the
                    //next edit. Empty names retain focus; last worm wraps.
                    if !busy && let Some(index) = name_fields.iter().position(|(id, _)| Some(*id) == enter_from) {
                        let next = if name_fields[index].1 { name_fields[(index + 1) % name_fields.len()].0 } else { name_fields[index].0 };
                        if name_fields[index].1 { ui::TextEdit::select_all(ui.ctx(), next); }
                        ui.memory_mut(|memory| memory.request_focus(next));
                    }
                    let human=layout.control(1015, dialog_layout::units(1015));
                    controls::at(ui,human,"human-controller",|ui| {
                        let response=ui.add_enabled_ui(!busy&&(new_controller||stored_cpu==0),|ui|
                            ui.add_sized(human.size(),ui::RadioButton::new(fields.cpu==0,human_caption.as_str()))).inner;
                        layout.track(1015, &response);
                        response.widget_info(||ui::WidgetInfo::selected(ui::WidgetType::RadioButton,response.enabled(),fields.cpu==0,human_name.as_str()));
                        controls::resource_hint(ui, &response, self.menu_panel.original_string(6));
                        if response.clicked() {fields.cpu=0;}
                    });
                    let computer=layout.control(1016, dialog_layout::units(1016));
                    controls::at(ui,computer,"computer-controller",|ui| {
                        let response=ui.add_enabled_ui(!busy&&(new_controller||stored_cpu!=0),|ui|
                            ui.add_sized(computer.size(),ui::RadioButton::new(fields.cpu!=0,computer_caption.as_str()))).inner;
                        layout.track(1016, &response);
                        response.widget_info(||ui::WidgetInfo::selected(ui::WidgetType::RadioButton,response.enabled(),fields.cpu!=0,computer_name.as_str()));
                        controls::resource_hint(ui, &response, self.menu_panel.original_string(7));
                        if response.clicked()&&fields.cpu==0 {fields.cpu=self.team_panel.frontend_cpu_difficulty.clamp(1,100);}
                    });
                    for (control,resource,label) in [(1064,147,"Human controller icon"),
                        (1063,143,"Computer controller icon"),(1061,145,"Computer difficulty icon")] {
                        let slot=layout.control(control, dialog_layout::units(control));
                        if let Some(texture)=self.menu_panel.original_icon_texture(resource) {
                            let ink=ui::Rect::from_min_size((slot.center()-texture.size_vec2()/2.0).floor(),texture.size_vec2());
                            // Native145 has32 source pixels in a30px slot. Keep
                            // every source pixel; the dialog is the clip owner.
                            ui.painter().with_clip_rect(dialog.intersect(ui.clip_rect())).image(texture.id(),ink,
                                ui::Rect::from_min_max(ui::Pos2::ZERO,ui::pos2(1.0,1.0)),ui::Color32::WHITE);
                        } else {
                            let response=ui.interact(slot,ui.id().with(("dialog131-icon",control)),ui::Sense::hover());
                            response.widget_info(||ui::WidgetInfo::labeled(ui::WidgetType::Label,true,format!("{label} unavailable")));
                            ui.ctx().accesskit_node_builder(response.id,|node|node.set_description(
                                "Optional external original icon is unavailable; no bitmap alias or invented illustration is substituted."));
                        }
                    }
                    let track=layout.control(1127, dialog_layout::units(1127));
                    controls::at(ui,track,"original-computer-trackbar",|ui| {
                        let mut difficulty=fields.cpu;
                        let response=ui.add_enabled_ui(!busy&&fields.cpu!=0,|ui|ui.add_sized(track.size(),
                            ui::Slider::new(&mut difficulty,1..=100).show_value(false)
                                .clamping(ui::SliderClamping::Edits))).inner;
                        layout.track(1127, &response);
                        // Like the existing numeric owner, only a genuine edit
                        // applies1..100. Imported i32 words survive passive draw.
                        if response.changed() {fields.cpu=difficulty;}
                        response.widget_info(||ui::WidgetInfo::slider(response.enabled(),f64::from(fields.cpu),"Computer difficulty slider"));
                        controls::resource_hint(ui, &response, self.menu_panel.original_string(10));
                        controls::focus(ui,&response);
                    });
                    let popup=layout.control(1027, dialog_layout::units(1027));
                    // The native closed combo face is21px; metadata retains its dropdown extent.
                    let speech=ui::Rect::from_min_size(popup.min, ui::vec2(popup.width(),21.0));
                    let unavailable = !self.team_bank_name_available(&fields.bank);
                    let previous_ink = ui.visuals().override_text_color;
                    ui.visuals_mut().override_text_color = Some(controls::attention_ink(ui, ui.id().with("speech-bank-attention"), unavailable));
                    let speech_input = input(ui,ui::Rect::from_min_max(speech.min,speech.max-ui::vec2(20.0,0.0)),"original-team-bank",
                        "Speech bank (up to 32 bytes)",&mut fields.bank,144,!busy);
                    layout.track(1027, &speech_input);
                    ui.visuals_mut().override_text_color = previous_ink;
                    controls::resource_hint(ui, &speech_input, self.menu_panel.original_string(32));
                    if unavailable { ui.ctx().accesskit_node_builder(speech_input.id, |node| node.set_description("Speech bank unavailable. Choose a saved or original speech bank.")); }
                    let bank=controls::button(ui,ui::Rect::from_min_size(speech.max-ui::vec2(20.0,21.0),ui::vec2(20.0,21.0)),
                        "choose-team-speech","…",!busy,self.team_panel.frontend_restore_bank);
                    layout.track(1027, &bank);
                    self.team_panel.frontend_restore_bank=false;
                    bank.widget_info(||ui::WidgetInfo::labeled(ui::WidgetType::Button,bank.enabled(),"Choose speech bank"));
                    controls::resource_hint(ui, &bank, self.menu_panel.original_string(32));
                    if bank.clicked() {self.team_panel.frontend_more=true;self.team_panel.frontend_more_from_bank=true;}
                    let cancel_button=controls::button(ui,layout.control(2, dialog_layout::units(2)),"cancel-original-team",cancel_caption.as_str(),true,false);
                    controls::resource_hint(ui, &cancel_button, self.menu_panel.original_string(11));
                    layout.track(2, &cancel_button);
                    cancel=cancel_button.clicked();
                    let delete=controls::button(ui,layout.control(3, dialog_layout::units(3)),"delete-original-team",delete_caption.as_str(),
                        !busy&&self.team_panel.selected.is_some(),false);
                    layout.track(3, &delete);
                    if !self.team_panel.frontend_more&&self.team_panel.frontend_delete.is_none()
                        &&self.team_panel.frontend_restore_file.is_some() {
                        if self.team_panel.frontend_restore_file==Some(delete.id) {
                            delete.request_focus();
                        } else {self.team_panel.frontend_restore_more=true;}
                        self.team_panel.frontend_restore_file=None;
                    }
                    controls::resource_hint(ui, &delete, self.menu_panel.original_string(47));
                    // SAME existing confirmation/delete owner as the library.
                    if delete.clicked() {
                        self.team_panel.frontend_restore_file=Some(delete.id);
                        self.team_panel.frontend_delete=self.team_panel.selected;
                    }
                    let accept=controls::button(ui,layout.control(1023, dialog_layout::units(1023)),"apply-original-team",
                        accept_caption.as_str(),!busy,false);
                    layout.track(1023, &accept);
                    apply=accept.clicked();
                    layout.finish(ui);
                });
                controls::at(ui, dialog_layout::extension(origin), "original-team-extensions", |ui| {
                    if self.team_panel.frontend_more || self.team_panel.frontend_delete.is_some() || self.team_panel.frontend_reload { ui.disable(); }
                    let extension=dialog_layout::extension(origin);
                    save=controls::button(ui,area(extension.min,0.0,0.0,80.0,20.0),"save-original-team","Save library",!busy,false).clicked();
                    let more=controls::button(ui,area(extension.min,86.0,0.0,178.0,20.0),"more-team-options",
                        "Team library and speech",!busy,self.team_panel.frontend_restore_more);
                    self.team_panel.frontend_restore_more=false;
                    if more.clicked() {self.team_panel.frontend_more=true;self.team_panel.frontend_more_from_bank=false;}
                    controls::at(ui,area(extension.min,270.0,0.0,90.0,20.0),"computer-difficulty",|ui| {
                        let mut difficulty=fields.cpu;
                        let response=ui.add_enabled_ui(!busy&&fields.cpu!=0,|ui|ui.add_sized(ui::vec2(90.0,20.0),
                            ui::DragValue::new(&mut difficulty).range(1..=100).clamp_existing_to_range(false))).inner;
                        if response.changed() {fields.cpu=difficulty;}
                        response.widget_info(|| {
                            let mut info=ui::WidgetInfo::drag_value(response.enabled(),f64::from(fields.cpu));
                            info.label=Some("CPU difficulty".to_owned());info
                        });
                        controls::resource_hint(ui, &response, self.menu_panel.original_string(10));
                        controls::focus(ui,&response);
                    });
                    // Explicit1/50/100 presets retain their existing semantics;
                    // none limits imported full words before a real activation.
                    for (label,value,x) in [("Easy",1,366.0),("Good",50,406.0),("Hard",100,446.0)] {
                        let response=controls::button(ui,area(extension.min,x,0.0,36.0,20.0),
                            ("computer-preset",value),label,!busy&&fields.cpu!=0,false);
                        if response.clicked() {fields.cpu=value;}
                        response.widget_info(||controls::selected_info(&format!("Computer {label} ({value})"),&response,fields.cpu==value));
                        controls::selection_semantics(ui,&response,fields.cpu==value,true);
                    }
                });
                controls::at(ui, area(origin,119.0,376.0,487.0,46.0), "original-team-status", |ui| {
                    let message = if busy { "Team operation in progress. Your fields and setup are retained.".to_owned() }
                        else if fields.cpu != 0 { format!("{} This computer team takes its turns automatically. Save the library to keep its difficulty.", self.team_panel.message) }
                        else { self.team_panel.message.clone() };
                    controls::hint_status_at(ui,ui.max_rect(),"original-team-help",&message,ui::FontId::proportional(13.0));
                });
            });
        });
        if fields.cpu != 0 {
            self.team_panel.frontend_cpu_difficulty = fields.cpu;
        }
        self.team_panel.fields = Some(fields);
        if cancel {
            self.request_back();
        } else if save {
            self.save_team_library();
        } else if apply {
            if from_setup {
                self.apply_library_teams();
            } else {
                self.team_panel.message = self
                    .team_panel
                    .commit_fields()
                    .map(|()| {
                        "Team edits retained. Save the library to keep them after restarting."
                            .to_owned()
                    })
                    .unwrap_or_else(|error| error);
            }
        }
        if self.team_panel.frontend_more
            && matches!(
                self.shell.view(),
                View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams)
            )
        {
            let response = ui::Modal::new(ui::Id::new("original-team-library-options")).show(ui.ctx(), |ui| {
                // Nested confirmations own input and default focus until closed.
                if self.team_panel.frontend_delete.is_some() || self.team_panel.frontend_reload {
                    ui.disable();
                }
                controls::classic_style(ui);
                ui.set_max_width((ui.ctx().content_rect().width() - 40.0).clamp(240.0, 620.0));
                ui::ScrollArea::vertical().max_height((ui.ctx().content_rect().height() - 120.0).max(120.0))
                    .show(ui, |ui| {
                        if self.team_panel.frontend_more_from_bank {
                            if let Some(picker) = self.team_panel.bank_picker { picker(self, ui); }
                            else { ui.label("Choose an available speech bank, or enter its name in the team form."); }
                        } else { self.original_team_library_files(ui); }
                    });
                let back = ui.button("Return to team details");
                controls::default_focus(ui, &back);
                back.clicked()
            });
            if response.inner || response.should_close() {
                self.team_panel.frontend_more = false;
                self.team_panel.frontend_restore_file = None;
                self.team_panel.frontend_restore_bank = self.team_panel.frontend_more_from_bank;
                self.team_panel.frontend_restore_more = !self.team_panel.frontend_more_from_bank;
            }
        }
        self.original_team_file_choices(ui.ctx());
        true
    }
}
