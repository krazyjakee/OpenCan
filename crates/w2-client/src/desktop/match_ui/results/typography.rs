//! Captured Results text role profile through the existing checked OS resolver.
//! Arial/weight tags are original evidence. The em profile is visual evidence,
//! not an asserted recovered GDI constructor size or a fit-to-width adjustment.
use std::sync::OnceLock;
use w2_ui as ui;
const MAX_DIAGNOSTIC_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug)]
pub(super) enum Role {
    Heading,
    Outcome,
    Time,
    Table,
}
impl Role {
    fn index(self) -> usize {
        match self {
            Self::Heading => 0,
            Self::Outcome => 1,
            Self::Time => 2,
            Self::Table => 3,
        }
    }
    fn request(self) -> ui::FrontendFontRequest<'static> {
        ui::FrontendFontRequest {
            name: "Arial",
            bold: matches!(self, Self::Heading | Self::Outcome),
            italic: false,
            charset: 0,
            half_points: match self {
                Self::Heading => 48,
                Self::Outcome | Self::Time => 24,
                Self::Table => 18,
            },
        }
    }
}

#[derive(Clone, Debug)]
struct Profile {
    font_id: ui::FontId,
    diagnostic: Option<String>,
}
impl Profile {
    fn from_resolution(
        role: Role,
        result: Result<ui::FrontendFontResolution, ui::FontResolutionError>,
    ) -> Self {
        match result {
            Ok(resolution) => Self {
                font_id: resolution.font_id,
                diagnostic: resolution.diagnostic.map(bounded),
            },
            Err(error) => Self {
                font_id: ui::FontId::proportional(match role {
                    Role::Heading => 32.0,
                    Role::Outcome | Role::Time => 16.0,
                    Role::Table => 12.0,
                }),
                diagnostic: Some(bounded(format!(
                    "Results {role:?} uses a modern fallback: {error}."
                ))),
            },
        }
    }
}
fn bounded(mut text: String) -> String {
    if text.len() > MAX_DIAGNOSTIC_BYTES {
        let mut end = MAX_DIAGNOSTIC_BYTES - 3;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("...");
    }
    text
}
fn profiles() -> &'static [Profile; 4] {
    static PROFILES: OnceLock<[Profile; 4]> = OnceLock::new();
    PROFILES.get_or_init(|| {
        [Role::Heading, Role::Outcome, Role::Time, Role::Table]
            .map(|role| Profile::from_resolution(role, ui::resolve_frontend_font(role.request())))
    })
}
pub(super) fn font_id(role: Role) -> ui::FontId {
    profiles()[role.index()].font_id.clone()
}

pub(super) fn description(role: Role, text: &str, purpose: &str) -> String {
    let mut description = purpose.to_owned();
    if let Some(note) = &profiles()[role.index()].diagnostic {
        description.push(' ');
        description.push_str(note);
    }
    if let Some(note) = ui::frontend_text_diagnostic(&font_id(role), text) {
        description.push(' ');
        description.push_str(&note);
    }
    bounded(description)
}

/// Native labels retain the complete resolver ID: named provider, weight,
/// charset and normalized text height. No RichText.size or advance scaling.
pub(super) fn label_at(
    ui: &mut ui::Ui,
    role: Role,
    rect: ui::Rect,
    text: &str,
    colour: ui::Color32,
) -> ui::Response {
    let mut child = ui.new_child(
        ui::UiBuilder::new()
            .id_salt((
                "results171-font",
                role.index(),
                rect.min.x.to_bits(),
                rect.min.y.to_bits(),
                text,
            ))
            .max_rect(rect),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.style_mut().override_font_id = Some(font_id(role));
    let response = child.add_sized(
        rect.size(),
        ui::Label::new(ui::RichText::new(text).color(colour)).truncate(),
    );
    child.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(description(role, text, "Results report text."))
    });
    response
}

pub(super) fn diagnostic_status(ui: &mut ui::Ui) {
    let notes = profiles()
        .iter()
        .filter_map(|profile| profile.diagnostic.as_deref())
        .collect::<Vec<_>>();
    if !notes.is_empty() {
        let message = bounded(notes.join(" "));
        let response = ui.label(&message);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label("Results typography status");
            node.set_value(message);
        });
    }
}
