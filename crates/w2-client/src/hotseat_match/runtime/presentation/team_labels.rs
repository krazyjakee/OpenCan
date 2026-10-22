//! Read-only labels for the actual prepared worm identities.
//! The supported owner does not model original +140 or the shared signed
//! presentation clock. Request the base selector explicitly; never substitute
//! a different actor field or invent a flash guard/clock observation.
use super::MatchCore;
use super::team_identity::{TeamLabelIdentity, TeamLabelProjection};
use w2_sim::worm_movement::PreparedControl;
use w2_ui::{self as ui, Color32, Painter, Rect, Sense, TextStyle};

fn project(core: &MatchCore, actor: &PreparedControl) -> Option<TeamLabelProjection> {
    let entry = actor.words().body.contact.landing.entry;
    let identity = TeamLabelIdentity::from_raw_team(entry.word_134)?;
    let team = core
        .configuration
        .teams
        .iter()
        .find(|team| u32::from(team.raw_team) == entry.word_134)?;
    let mut label = identity.project_base_label(team, entry.word_138, actor.health()?.current)?;
    debug_assert_eq!(label.appearance.selector, identity.text_selector);
    label.appearance.rgb = core
        .resources
        .team_label_styles
        .style(identity.text_selector)
        .and_then(super::FontInkStyle::single_rgb);
    Some(label)
}

pub(super) fn draw(
    ui: &ui::Ui,
    painter: &Painter,
    core: &MatchCore,
    actor: &PreparedControl,
    slot: usize,
    sprite: Rect,
) {
    //Original41a364/41a400: signed8fb4>=1 suppresses the name;
    //>=2 suppresses health too. This view preference owns no Core state.
    let detail = ui
        .ctx()
        .data(|data| data.get_temp::<u8>(ui::Id::new("classic129-label-detail")))
        .unwrap_or(0);
    if detail >= 2 {
        return;
    }
    let Some(label) = project(core, actor) else {
        return;
    };
    let foreground = label
        .appearance
        .rgb
        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
        .unwrap_or(ui.visuals().text_color());
    // Keep the established readable/accessible fallback. A usable original
    // byte map now draws actual multicolour glyphs, without tinting their pixels
    // or assigning this font to any other HUD/Results role.
    let style = core
        .resources
        .team_label_styles
        .style(label.appearance.selector);
    let anchor = sprite.center_top() - ui::vec2(0.0, 4.0);
    //41a2a0 proves the raw worm-name/health role and base selector. Do not
    //encode the lossy accessible team/TnWn string as guessed original bytes.
    let entry = actor.words().body.contact.landing.entry;
    let raw_name = core
        .configuration
        .teams
        .iter()
        .find(|team| u32::from(team.raw_team) == entry.word_134)
        .and_then(|team| {
            super::team_identity::worm_label_name(
                team,
                entry.word_138,
                core.configuration.cpu_team(team.raw_team),
            )
        });
    let bitmap = match (style, raw_name) {
        (Some(style), Some(name)) => crate::desktop::match_ui::paint_name_health(
            painter,
            style.bitmap(),
            label.appearance.selector,
            if detail == 0 { name.as_slice() } else { &[] },
            label.health.as_bytes(),
            anchor,
            label.appearance.rgb.map(contrast_background),
        ),
        _ => Err("Original raw label/font source is unavailable."),
    };
    let bitmap_drawn = bitmap.is_ok();
    let (rect, glyph_status) = match bitmap {
        Ok(rect) => (
            rect,
            "Prepared original byte glyphs; host label anchor/badge remains a presentation fallback.",
        ),
        Err(reason) => {
            let text = if detail == 0 {
                format!("{} · Health: {}", label.name, label.health)
            } else {
                format!("Health: {}", label.health)
            };
            let galley =
                painter.layout_no_wrap(text, TextStyle::Small.resolve(ui.style()), foreground);
            let rect = Rect::from_min_size(
                anchor - ui::vec2(galley.size().x / 2.0, galley.size().y),
                galley.size(),
            );
            if let Some(rgb) = label.appearance.rgb {
                painter.rect_filled(rect.expand(2.0), 2.0, contrast_background(rgb));
            }
            painter.galley(rect.min, galley, foreground);
            (rect, reason)
        }
    };
    let palette_description = if let Some(style) = style {
        let inks = style.inks();
        if inks.len() > 1 && !bitmap_drawn {
            let width = rect.width().clamp(32.0, 96.0) / inks.len() as f32;
            for (index, ink) in inks.iter().enumerate() {
                let swatch = Rect::from_min_size(
                    ui::pos2(rect.left() + index as f32 * width, rect.bottom() + 1.0),
                    ui::vec2(width, 3.0),
                );
                painter.rect_filled(
                    swatch,
                    0.0,
                    Color32::from_rgb(ink.rgb[0], ink.rgb[1], ink.rgb[2]),
                );
            }
        }
        let colours = inks
            .iter()
            .map(|ink| {
                format!(
                    "#{:02X}{:02X}{:02X}: {} ink pixels",
                    ink.rgb[0], ink.rgb[1], ink.rgb[2], ink.pixels
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "Original font {} palette: {}",
            label.appearance.font_name.unwrap_or("unknown"),
            if colours.is_empty() {
                "no observed nonzero ink"
            } else {
                &colours
            }
        )
    } else {
        core.resources
            .team_label_styles
            .diagnostic(label.appearance.selector)
            .unwrap_or("Original team font palette is unavailable.")
            .to_owned()
    };
    let description = format!("{palette_description}; {glyph_status}");
    let response = ui.interact(
        rect,
        ui.id().with(("prepared-worm-label", slot)),
        Sense::hover(),
    );
    response.widget_info(|| {
        ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &label.accessible_text)
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(description.clone())
    });
    response.on_hover_text(description);
}

fn contrast_background(rgb: [u8; 3]) -> Color32 {
    let linear = rgb.map(|value| {
        let channel = f64::from(value) / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    let luminance = linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722;
    if 1.05 / (luminance + 0.05) > (luminance + 0.05) / 0.05 {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}
