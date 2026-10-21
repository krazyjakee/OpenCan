//! Owned direction controls consumed by the normal match viewport.
//! Responses propose ordinary commands; drawing never writes simulation.
use w2_ui as ui;

pub(in crate::hotseat_match) fn direction_controls(
    ui: &mut ui::Ui,
    selected: Option<i32>,
    available: bool,
) -> Option<i32> {
    let mut proposal = None;
    ui.push_id("normal-strike-direction", |ui| {
        let label = match selected {
            Some(1) => "Strike direction: from left",
            Some(-1) => "Strike direction: from right",
            _ => "Choose a strike direction before firing.",
        };
        let status = ui.add(ui::Label::new(label).wrap());
        ui.ctx().accesskit_node_builder(status.id, |node| {
            node.set_live(ui::accesskit::Live::Polite);
            node.set_live_atomic();
        });
        ui.add_enabled_ui(available, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [("Strike from left", 1), ("Strike from right", -1)] {
                    let response = ui.selectable_label(selected == Some(value), label);
                    let clipped = !ui.clip_rect().contains_rect(response.rect);
                    if response.gained_focus() || (response.has_focus() && clipped) {
                        response.scroll_to_me(Some(ui::Align::Center));
                    }
                    if response.clicked() {
                        let frame = ui.ctx().cumulative_frame_nr();
                        let claimed = ui::Id::new("normal-strike-direction-claimed-frame");
                        let first = ui.ctx().data_mut(|data| {
                            if data.get_temp::<u64>(claimed) == Some(frame) {
                                false
                            } else {
                                data.insert_temp(claimed, frame);
                                true
                            }
                        });
                        if first {
                            proposal = Some(value);
                        }
                    }
                }
            });
        });
    });
    proposal
}
