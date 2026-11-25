//! What one completed pass hands to the native host.
use super::*;

#[derive(Clone, Debug)]
pub enum OutputEvent {
    Clicked(WidgetInfo),
    FocusGained(WidgetInfo),
    ValueChanged(WidgetInfo),
    TextSelectionChanged(WidgetInfo),
}
/// Semantic pointer role for the OS host. Original frontend.exe sets only
/// IDC_ARROW/IDC_WAIT and terrain IDC_SIZEALL; EDIT controls supply the I-beam, and
/// worms2.exe hides the OS pointer with ShowCursor(FALSE) during a match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorIcon {
    #[default]
    Default,
    Text,
    Move,
    Wait,
    Hidden,
}
#[derive(Clone, Debug, Default)]
pub struct PlatformOutput {
    pub events: Vec<OutputEvent>,
    pub accesskit_update: Option<accesskit::TreeUpdate>,
    pub copied_text: String,
    pub cursor_icon: CursorIcon,
}
#[derive(Clone, Debug)]
pub enum ViewportCommand {
    Close,
    Title(String),
    InnerSize(Vec2),
    Fullscreen(bool),
    /// Open the platform's native file dialog; the outcome arrives as
    /// `InputState::file_dialog` in a later frame. Ignored while one is open.
    PickFile(FilePickRequest),
    /// Open the platform's native folder picker; the outcome arrives as
    /// `InputState::file_dialog` in a later frame. Ignored while one is open.
    PickFolder(FolderPickRequest),
    /// Keep the pointer inside the window while it has focus, or let it go.
    /// Platforms that cannot confine it (macOS) leave it free.
    ConfineCursor(bool),
}
#[derive(Clone, Debug, Default)]
pub struct FilePickRequest {
    pub title: String,
    pub filter_name: String,
    /// Extensions without the dot, e.g. `["exe", "EXE"]`.
    pub extensions: Vec<String>,
    pub directory: Option<std::path::PathBuf>,
}
#[derive(Clone, Debug, Default)]
pub struct FolderPickRequest {
    pub title: String,
    pub directory: Option<std::path::PathBuf>,
}
#[derive(Clone, Debug, Default)]
pub struct ViewportOutput {
    pub commands: Vec<ViewportCommand>,
    pub repaint_delay: Duration,
}
#[derive(Clone, Debug, Default)]
pub struct FullOutput {
    pub platform_output: PlatformOutput,
    pub textures_delta: TexturesDelta,
    pub shapes: Vec<ClippedShape>,
    pub pixels_per_point: f32,
    pub viewport_output: BTreeMap<ViewportId, ViewportOutput>,
}
