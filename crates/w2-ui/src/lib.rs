//! Game-owned drawing, controls, focus and native window integration.
//! No simulation, resource-path or executable-launch ownership.
mod containers;
mod context;
mod font;
mod geometry;
pub mod gpu;
mod indexed;
mod input;
pub mod native;
mod paint;
mod scale;
#[cfg(test)]
mod test_input;
pub use scale::{ORIGINAL_SURFACE_SIZE, ORIGINAL_UI_SIZE, UiScalePolicy, UiScaleResolution};
pub mod style;
mod ui;
mod widgets;
pub use accesskit;
pub use containers::*;
pub use context::*;
pub use font::frontend::FontRequest as FrontendFontRequest;
pub use font::frontend::{
    FontRequest, FontResolutionError, FrontendFontResolution, frontend_half_points_to_pixels,
    frontend_text_diagnostic, frontend_twips_to_pixels, resolve_frontend_font,
};
pub use font::menu::MenuFont;
pub use geometry::*;
pub use indexed::*;
pub use input::*;
pub use native::{ViewportBuilder, show_error_dialog};
pub use paint::*;
pub use style::*;
pub use ui::*;
pub use widgets::*;
pub mod epaint {
    pub use crate::{ClippedShape, Mesh, Shape, TextShape};
}
pub mod text {
    pub use crate::LayoutJob;
}
