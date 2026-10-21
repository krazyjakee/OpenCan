//! A portable client Help route; the unbound original WinHelp route is explicit.
use super::*;
use crate::frontend_menu::help::{
    CLIENT_GUIDE, HelpResources, NotesAvailability, ORIGINAL_HELP_DIAGNOSTIC,
};

#[derive(Default)]
pub(super) struct HelpPanel {
    pub(super) open: bool,
    returning_from_notes: bool,
    restore_notes: bool,
    caller: Option<ui::Id>,
}

impl DesktopShell {
    pub(in crate::desktop) fn open_frontend_help(&mut self, ctx: &ui::Context) {
        self.menu_panel.help.open = true;
        self.menu_panel.help.caller = ctx.memory(|memory| memory.focused());
    }

    /// The fallback Home uses the same action even before artwork is imported.
    pub(in crate::desktop) fn frontend_help_button(&mut self, ui: &mut ui::Ui) {
        let response = ui.button("Help");
        controls::focus(ui, &response);
        if response.clicked() {
            self.open_frontend_help(ui.ctx());
        }
    }

    pub(super) fn maintain_frontend_help_return(&mut self) {
        if self.menu_panel.help.returning_from_notes && !self.menu_panel.about.open {
            self.menu_panel.help.returning_from_notes = false;
            self.menu_panel.help.open = true;
            self.menu_panel.help.restore_notes = true;
            self.menu_panel.restore_action = None;
        }
    }

    pub(super) fn frontend_help_open(&self) -> bool {
        self.menu_panel.help.open || self.menu_panel.help.returning_from_notes
    }

    pub(super) fn show_frontend_help(&mut self, ctx: &ui::Context) {
        if !self.menu_panel.help.open {
            return;
        }
        let resources = self.source.as_deref().map(HelpResources::inspect);
        let mut notes = false;
        let response = ui::Modal::new(ui::Id::new("portable-client-help")).show(ctx, |ui| {
            controls::classic_style(ui);
            ui.set_width((ctx.content_rect().width() - 48.0).clamp(220.0, 560.0));
            ui.heading("Help");
            let height = (ctx.content_rect().height() - 210.0).max(100.0);
            ui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                let mut guide = CLIENT_GUIDE;
                let text = ui.add(ui::TextEdit::multiline(&mut guide).desired_width(f32::INFINITY)
                    .desired_rows(12).id_salt("portable-client-guide"));
                text.widget_info(|| {
                    let mut info = ui::WidgetInfo::text_edit(text.enabled(), CLIENT_GUIDE, CLIENT_GUIDE, "");
                    info.label = Some("Client guide".to_owned()); info
                });
                controls::focus(ui, &text);
                controls::status(ui, ORIGINAL_HELP_DIAGNOSTIC);
                let inventory = match &resources {
                    Some(HelpResources { manual: Some(info), .. }) => format!("Supplied manual.pdf is indexed ({} bytes). PDF reading is unavailable in this client.", info.bytes),
                    Some(_) => "No supplied manual.pdf is indexed in the selected data folder.".to_owned(),
                    None => "Choose an original data folder in Settings to read its supplied notes.".to_owned(),
                };
                ui.label(inventory);
                match resources.as_ref().map(|resources| &resources.notes) {
                    Some(NotesAvailability::Missing) => { ui.label("Data/About.rtf is missing. Previously accepted notes remain available through Credits."); },
                    Some(NotesAvailability::Oversized(bytes)) => { ui.label(format!("Data/About.rtf exceeds the 64 KiB reader bound ({bytes} bytes).")); },
                    _ => {},
                }
            });
            ui.horizontal(|ui| {
                let available = matches!(resources.as_ref().map(|resources| &resources.notes), Some(NotesAvailability::Available(_)));
                let read = ui.add_enabled(available && !self.worker.busy(), ui::Button::new("Read supplied notes"));
                controls::focus(ui, &read);
                if self.menu_panel.help.restore_notes && read.enabled() {
                    read.request_focus(); self.menu_panel.help.restore_notes = false;
                }
                notes = read.clicked();
                let back = ui.button("Back from Help"); controls::default_focus(ui, &back); back.clicked()
            }).inner
        });
        if notes {
            self.menu_panel.help.open = false;
            self.menu_panel.help.returning_from_notes = true;
            self.open_frontend_about();
        } else if response.inner || response.should_close() {
            self.menu_panel.help.open = false;
            self.menu_panel.restore_action = Some(Action::Help);
            if let Some(caller) = self.menu_panel.help.caller.take() {
                ctx.memory_mut(|memory| memory.request_focus(caller));
            }
        }
    }
}
