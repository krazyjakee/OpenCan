//! Single-buffer Credits layout through the shared native font and paragraph
//! engine. No alternate glyph metrics, cursor geometry or rendering cache.
use super::projection::Projection;
use super::*;
use crate::StringErr;

pub(super) struct DocumentLayout {
    pub galley: Arc<ui::Galley>,
    pub diagnostics: Vec<String>,
}

pub(super) fn document(
    ui: &ui::Ui,
    document: &Document,
    width: f32,
) -> Result<DocumentLayout, String> {
    if !width.is_finite() || width <= 0.0 {
        return Err("The supplied document has no finite viewport width.".to_owned());
    }
    let projection = Projection::new(document)?;
    let mut job = ui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let mut diagnostics = Vec::new();
    for run in &projection.runs {
        let request = ui::FrontendFontRequest {
            name: run.font.map_or("", |font| font.name.as_str()),
            bold: run.style.bold,
            italic: run.style.italic,
            charset: run.font.map_or(0, |font| font.charset),
            half_points: run.style.half_points,
        };
        let resolved = ui::resolve_frontend_font(request).string_err()?;
        if let Some(message) = resolved.diagnostic
            && !diagnostics.contains(&message)
        {
            diagnostics.push(message);
        }
        let color =
            ui::Color32::from_rgb(run.style.color[0], run.style.color[1], run.style.color[2]);
        if let Some(message) = ui::frontend_text_diagnostic(
            &resolved.font_id,
            &projection.text[run.byte_range.clone()],
        ) && !diagnostics.contains(&message)
        {
            diagnostics.push(message);
        }
        job.append(
            &projection.text[run.byte_range.clone()],
            0.0,
            ui::TextFormat {
                font_id: resolved.font_id,
                color,
                italics: resolved.italics,
                underline: if run.style.underline {
                    ui::Stroke::new(1.0, color)
                } else {
                    ui::Stroke::NONE
                },
                ..Default::default()
            },
        );
    }
    let mut paragraphs = Vec::with_capacity(projection.paragraphs.len());
    for paragraph in &projection.paragraphs {
        let source = paragraph.format;
        // Stops are absolute from the document content origin; the
        // shared engine extends them using this source default interval.
        let stops: Vec<_> = source
            .tabs
            .iter()
            .map(|value| ui::frontend_twips_to_pixels(*value))
            .collect();
        let mut paragraph_layout = ui::ParagraphLayout::new(paragraph.byte_range.clone());
        paragraph_layout.alignment = match paragraph.alignment {
            crate::frontend_menu::document::Alignment::Left => ui::Align::Min,
            crate::frontend_menu::document::Alignment::Center => ui::Align::Center,
            crate::frontend_menu::document::Alignment::Right => ui::Align::Max,
        };
        paragraph_layout.left_indent = ui::frontend_twips_to_pixels(source.left_twips);
        paragraph_layout.right_indent = ui::frontend_twips_to_pixels(source.right_twips);
        paragraph_layout.first_line_indent = ui::frontend_twips_to_pixels(source.first_twips);
        paragraph_layout.space_before = ui::frontend_twips_to_pixels(source.before_twips);
        paragraph_layout.space_after = ui::frontend_twips_to_pixels(source.after_twips);
        paragraph_layout.tab_stops = stops;
        paragraph_layout.default_tab_width =
            ui::frontend_twips_to_pixels(projection.default_tab_twips);
        paragraphs.push(paragraph_layout);
    }
    let galley = ui
        .fonts_mut(|fonts| fonts.layout_document(job, &paragraphs))
        .string_err()?;
    Ok(DocumentLayout {
        galley,
        diagnostics,
    })
}
