//! Original picturedialog292 award buttons; selection borrows the immutable Results report.
//! The original8pt template is not the main report's generated Arial font role.
use crate::desktop::frontend_ui::{MenuPanel, controls, dialog_geometry::Layout};
use w2_ui as ui;

struct Award {
    image: u16,
    control: u32,
    label: &'static str,
    units: [i32; 4],
    unavailable: &'static str,
}

/// Original262/264 and265/266 normal/pressed pairs. The pinned resource tree
/// has no263/267 bitmap: hover retains the normal image, with semantic focus.
pub(super) fn pictured(panel: Option<&MenuPanel>) -> bool {
    panel.is_some_and(|panel| {
        [262, 265]
            .into_iter()
            .all(|id| panel.original_texture(id).is_some())
    })
}

pub(super) fn paint(
    ui: &mut ui::Ui,
    panel: Option<&MenuPanel>,
    origin: ui::Pos2,
    clip: ui::Rect,
    available: bool,
) {
    let awards = [
        Award {
            image: 262,
            control: 1003,
            label: "Individual Awards",
            units: [267, 151, 50, 52],
            unavailable: "Individual awards are unavailable. This report retains actual health and round observations.",
        },
        Award {
            image: 265,
            control: 1004,
            label: "Team Awards",
            units: [319, 145, 95, 62],
            unavailable: "Team awards are unavailable. This report retains actual health and round observations.",
        },
    ];
    //292's6x13 dialog-unit declarations plus the retained parent inset give
    //the captured404,270/482,261 source-pixel anchors exactly. The numeric
    //report remains its custom painter, not another invented dialog template.
    let layout = Layout::from_template(
        panel.and_then(|panel| panel.original_template(292)),
        origin + ui::vec2(3.0, 25.0),
    );
    let mut child = ui.new_child(
        ui::UiBuilder::new()
            .id_salt("results171-awards")
            .max_rect(clip),
    );
    child.set_clip_rect(clip.intersect(ui.clip_rect()));
    layout.apply_font(&mut child);
    for award in awards {
        let rect = layout.control(award.control, award.units);
        let response = if let Some(panel) =
            panel.filter(|panel| panel.original_texture(award.image).is_some())
        {
            controls::bitmap_button_with_ink(
                &mut child,
                panel,
                (rect, rect),
                [
                    award.image,
                    award.image,
                    if panel
                        .original_texture(if award.image == 262 { 264 } else { 266 })
                        .is_some()
                    {
                        if award.image == 262 { 264 } else { 266 }
                    } else {
                        award.image
                    },
                ],
                award.label,
                available,
                false,
            )
        } else {
            controls::button(
                &mut child,
                rect,
                ("results171-award", award.image),
                award.label,
                available,
                false,
            )
        };
        layout.track(award.control, &response);
        if layout.default_button() == Some(award.control) {
            controls::default_focus(&child, &response);
        }
        if response.clicked() {
            super::report::select(
                child.ctx(),
                if award.image == 262 {
                    super::report::ReportView::IndividualAwards
                } else {
                    super::report::ReportView::TeamAwards
                },
            );
        }
        child.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(if available {
                "Open recorded award leaders and ties without changing the match."
            } else {
                award.unavailable
            })
        });
        response.on_disabled_hover_text(award.unavailable);
    }
    layout.finish(&child);
}
