//! Presentation geometry for the resource viewer, independent of image decoding.
//!
//! Source pixels never change when the camera, viewport, or UI scale changes.
//! Coordinates returned here are local to a viewport measured in logical points;
//! the native adapter adds its viewport origin and chooses texture filtering.

/// Maximum requested magnification relative to the fitted image.
pub const MAX_ZOOM: f64 = 64.0;
/// Explicit magnification controls use physical pixels, independently of UI text scale.
pub const MIN_PIXEL_SCALE: f64 = 0.25;
pub const MAX_PIXEL_SCALE: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling {
    Nearest,
    Linear,
}

/// Immutable dimensions of the decoded resource, in source pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelSize {
    width: u32,
    height: u32,
}

impl PixelSize {
    pub fn new(width: u32, height: u32) -> Option<Self> {
        (width != 0 && height != 0).then_some(Self { width, height })
    }

    pub fn width(self) -> u32 {
        self.width
    }

    pub fn height(self) -> u32 {
        self.height
    }
}

/// Camera coverage in logical points, with the physical display scale kept separate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    width_points: f64,
    height_points: f64,
    pixels_per_point: f64,
}

impl Viewport {
    /// Reject invalid or overflowing dimensions rather than producing an invalid rectangle.
    pub fn new(width_points: f64, height_points: f64, pixels_per_point: f64) -> Option<Self> {
        let dimensions = [width_points, height_points, pixels_per_point];
        if dimensions
            .iter()
            .any(|value| !value.is_normal() || *value <= 0.0)
        {
            return None;
        }
        for dimension in [width_points, height_points] {
            let physical = dimension * pixels_per_point;
            let smallest_source_scale = dimension / f64::from(u32::MAX);
            if !physical.is_normal()
                || !smallest_source_scale.is_normal()
                || !(smallest_source_scale * pixels_per_point).is_normal()
                || !(physical * MAX_ZOOM).is_finite()
                || !(dimension * MAX_ZOOM).is_finite()
            {
                return None;
            }
        }
        Some(Self {
            width_points,
            height_points,
            pixels_per_point,
        })
    }

    pub fn width_points(self) -> f64 {
        self.width_points
    }

    pub fn height_points(self) -> f64 {
        self.height_points
    }

    pub fn pixels_per_point(self) -> f64 {
        self.pixels_per_point
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalingMode {
    /// Prefer integer physical pixels per source pixel and nearest sampling.
    Classic,
    /// Continuous aspect-correct fit and zoom; filtering belongs to the adapter.
    Adaptive,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Bounded image framing only. This type contains no simulation or collision state.
#[derive(Clone, Debug)]
pub struct ViewerCamera {
    source: PixelSize,
    viewport: Viewport,
    mode: ScalingMode,
    zoom: f64,
    pixel_scale: Option<f64>,
    continuous_world_zoom: bool,
    pan: ViewPoint,
    world_bounds: Option<[f64; 4]>,
}

impl ViewerCamera {
    pub fn new(source: PixelSize, viewport: Viewport, mode: ScalingMode) -> Self {
        Self {
            source,
            viewport,
            mode,
            zoom: 1.0,
            pixel_scale: None,
            continuous_world_zoom: false,
            pan: ViewPoint { x: 0.0, y: 0.0 },
            world_bounds: None,
        }
    }

    ///Normal gameplay can follow outside the terrain image. Other viewers
    ///retain image coverage unless their owner explicitly supplies bounds.
    pub fn set_world_bounds(&mut self, bounds: [f64; 4]) -> bool {
        if bounds
            .iter()
            .any(|value| !value.is_finite() || value.abs() > 32768.0)
            || bounds[0] >= bounds[2]
            || bounds[1] >= bounds[3]
        {
            return false;
        }
        self.world_bounds = Some(bounds);
        self.clamp_pan();
        true
    }

    pub fn source_size(&self) -> PixelSize {
        self.source
    }

    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    pub fn mode(&self) -> ScalingMode {
        self.mode
    }

    /// Fitted views refit; navigated views retain physical magnification and source focus.
    pub fn set_viewport(&mut self, viewport: Viewport) {
        if self.viewport != viewport {
            let fitted = self.pixel_scale.is_none() && self.zoom == 1.0;
            let center = self.source_center();
            let scale = self.physical_scale();
            self.viewport = viewport;
            self.fit();
            if !fitted {
                self.set_pixel_scale(scale);
                self.center_on(center.x, center.y);
            }
        }
    }

    pub fn set_mode(&mut self, mode: ScalingMode) {
        if self.mode != mode {
            let fitted = self.pixel_scale.is_none() && self.zoom == 1.0;
            let center = self.source_center();
            let scale = self.physical_scale();
            self.mode = mode;
            self.fit();
            if !fitted {
                self.set_pixel_scale(scale);
                self.center_on(center.x, center.y);
            }
        }
    }

    /// Restore fitted framing and centered pan.
    pub fn fit(&mut self) {
        self.zoom = 1.0;
        self.pixel_scale = None;
        self.pan = ViewPoint { x: 0.0, y: 0.0 };
        if self.world_bounds.is_some() {
            self.clamp_pan();
        }
    }

    /// Requested magnification relative to fit. Classic rounding can reduce actual scale.
    #[cfg(test)]
    pub fn zoom(&self) -> f64 {
        if self.pixel_scale.is_some() {
            (self.physical_scale() / self.fit_physical_scale()).min(f64::MAX)
        } else {
            self.zoom
        }
    }

    /// Zoom about the viewport center. Invalid factors leave the camera unchanged.
    #[cfg(test)]
    pub fn zoom_by(&mut self, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        if self.pixel_scale.is_some() {
            self.set_pixel_scale(
                (self.physical_scale() * factor).clamp(MIN_PIXEL_SCALE, self.max_physical_scale()),
            );
            return;
        }
        let old_scale = self.scale_points_per_pixel();
        self.zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        let ratio = self.scale_points_per_pixel() / old_scale;
        self.pan.x *= ratio;
        self.pan.y *= ratio;
        self.clamp_pan();
    }

    /// Move the image by a logical-point delta while retaining coverage of the viewport.
    /// An image smaller than the viewport remains centered on that axis.
    pub fn pan_by(&mut self, dx_points: f64, dy_points: f64) {
        if !dx_points.is_finite() || !dy_points.is_finite() {
            return;
        }
        self.pan.x += dx_points;
        self.pan.y += dy_points;
        self.clamp_pan();
    }

    /// Aspect-correct logical-point scale; physical pixel scale is this value times DPI.
    /// Classic floors physical scales of at least one, falling back to continuous downscale
    /// when the whole image cannot fit at one physical pixel per source pixel.
    pub fn scale_points_per_pixel(&self) -> f64 {
        let physical = self
            .pixel_scale
            .unwrap_or_else(|| self.fit_physical_scale() * self.zoom);
        let physical = match self.mode {
            ScalingMode::Classic if physical >= 1.0 && !self.continuous_world_zoom => {
                physical.floor()
            }
            _ => physical,
        };
        physical / self.viewport.pixels_per_point
    }

    ///A normal-world user zoom can retain fractional magnification while the
    ///Classic sampler and physical-grid origin stay nearest/pixel aligned.
    ///Frontend and HUD use their separate integer host transform. Other image
    ///viewers keep their historical quantized Classic policy by default. Disabling
    ///this opt-in restores Classic quantization while retaining the source centre.
    pub(crate) fn set_continuous_world_zoom(&mut self, enabled: bool) {
        if self.continuous_world_zoom != enabled {
            let center = self.source_center();
            let physical = self.physical_scale();
            self.continuous_world_zoom = enabled;
            self.set_pixel_scale(physical);
            self.center_on(center.x, center.y);
        }
    }

    fn max_physical_scale(&self) -> f64 {
        if self.continuous_world_zoom {
            f64::from(u8::MAX)
        } else {
            MAX_PIXEL_SCALE
        }
    }

    fn fit_physical_scale(&self) -> f64 {
        let raw_fit = (self.viewport.width_points / f64::from(self.source.width))
            .min(self.viewport.height_points / f64::from(self.source.height));
        let fit_physical =
            (raw_fit * self.viewport.pixels_per_point).min(self.max_physical_scale());
        match self.mode {
            ScalingMode::Classic if fit_physical >= 1.0 => fit_physical.floor(),
            _ => fit_physical,
        }
    }

    pub fn physical_scale(&self) -> f64 {
        self.scale_points_per_pixel() * self.viewport.pixels_per_point
    }

    /// Fit remains available below this range. Explicit pixel magnification can reach
    /// a readable 1x/4x even when a tiny viewport fits a very large landscape.
    pub fn set_pixel_scale(&mut self, physical: f64) {
        if !physical.is_finite() || physical <= 0.0 {
            return;
        }
        let physical = physical.clamp(MIN_PIXEL_SCALE, self.max_physical_scale());
        let scale = physical / self.viewport.pixels_per_point;
        if !scale.is_normal()
            || !(scale * f64::from(self.source.width)).is_finite()
            || !(scale * f64::from(self.source.height)).is_finite()
        {
            return;
        }
        let center = self.source_center();
        self.pixel_scale = Some(physical);
        self.zoom = 1.0;
        self.pan = ViewPoint { x: 0.0, y: 0.0 };
        self.center_on(center.x, center.y);
        self.clamp_pan();
    }

    pub fn source_center(&self) -> ViewPoint {
        let rect = self.image_rect();
        let scale = self.scale_points_per_pixel();
        ViewPoint {
            x: (self.viewport.width_points * 0.5 - rect.left) / scale,
            y: (self.viewport.height_points * 0.5 - rect.top) / scale,
        }
    }

    pub fn center_on(&mut self, x: f64, y: f64) {
        if self.world_bounds.is_some() && x.is_finite() && y.is_finite() {
            let scale = self.scale_points_per_pixel();
            self.pan = ViewPoint {
                x: (f64::from(self.source.width) * 0.5 - x) * scale,
                y: (f64::from(self.source.height) * 0.5 - y) * scale,
            };
            self.clamp_pan();
            return;
        }
        if let Some(point) = self.source_to_view(x, y) {
            self.pan_by(
                self.viewport.width_points * 0.5 - point.x,
                self.viewport.height_points * 0.5 - point.y,
            );
        }
    }

    pub fn focus_source(&mut self, x: f64, y: f64, physical_scale: f64) {
        if self.in_source(x, y) || self.world_bounds.is_some() && x.is_finite() && y.is_finite() {
            self.set_pixel_scale(physical_scale);
            self.center_on(x, y);
        }
    }

    /// Adaptive keeps integer magnification sharp; fractional scaling/downsampling
    /// uses the backend's linear sampler. Both consume the same padded atlas.
    pub fn sampling(&self) -> Sampling {
        let scale = self.physical_scale();
        if self.mode == ScalingMode::Classic
            || (scale >= 1.0 && (scale - scale.round()).abs() < 1e-6)
        {
            Sampling::Nearest
        } else {
            Sampling::Linear
        }
    }

    /// Final draw/pick rectangle including the native viewport origin. Classic
    /// aligns that origin to the physical grid as well as aligning its local pan.
    pub fn image_rect_at(&self, origin: ViewPoint) -> ViewRect {
        let mut rect = self.image_rect();
        if !origin.x.is_finite() || !origin.y.is_finite() {
            return rect;
        }
        rect.left += origin.x;
        rect.top += origin.y;
        if self.mode == ScalingMode::Classic {
            let dpi = self.viewport.pixels_per_point;
            rect.left = (rect.left * dpi).round() / dpi;
            rect.top = (rect.top * dpi).round() / dpi;
        }
        rect
    }

    /// Image destination in viewport-local logical points.
    /// Classic rounds the origin onto the viewport's physical pixel grid. The adapter
    /// should align the viewport origin to the display pixel grid as well. The result is
    /// clamped to preserve fit or zoomed coverage; subpixel viewport edges may therefore
    /// require a fractional origin at a boundary. Downscaled images retain
    /// aspect ratio even though their individual pixels cannot align to physical pixels.
    pub fn image_rect(&self) -> ViewRect {
        let scale = self.scale_points_per_pixel();
        let width = f64::from(self.source.width) * scale;
        let height = f64::from(self.source.height) * scale;
        let mut left = (self.viewport.width_points - width) * 0.5 + self.pan.x;
        let mut top = (self.viewport.height_points - height) * 0.5 + self.pan.y;
        if self.mode == ScalingMode::Classic {
            let dpi = self.viewport.pixels_per_point;
            left = (left * dpi).round() / dpi;
            top = (top * dpi).round() / dpi;
        }
        if self.world_bounds.is_none() && width > self.viewport.width_points {
            left = left.clamp(self.viewport.width_points - width, 0.0);
        } else if self.world_bounds.is_none() {
            left = left.clamp(0.0, self.viewport.width_points - width);
        }
        if self.world_bounds.is_none() && height > self.viewport.height_points {
            top = top.clamp(self.viewport.height_points - height, 0.0);
        } else if self.world_bounds.is_none() {
            top = top.clamp(0.0, self.viewport.height_points - height);
        }
        ViewRect {
            left,
            top,
            width,
            height,
        }
    }

    /// Map a point on the closed source rectangle, including its right/bottom edges.
    pub fn source_to_view(&self, x: f64, y: f64) -> Option<ViewPoint> {
        if !self.in_source(x, y) {
            return None;
        }
        let rect = self.image_rect();
        let scale = self.scale_points_per_pixel();
        Some(ViewPoint {
            x: rect.left + x * scale,
            y: rect.top + y * scale,
        })
    }

    /// Map a visible viewport point onto the source, rejecting letterbox space.
    /// Like source_to_view this maps continuous coordinates, not an integer pixel index.
    pub fn view_to_source(&self, x: f64, y: f64) -> Option<ViewPoint> {
        if !x.is_finite()
            || !y.is_finite()
            || x < 0.0
            || y < 0.0
            || x > self.viewport.width_points
            || y > self.viewport.height_points
        {
            return None;
        }
        let rect = self.image_rect();
        let scale = self.scale_points_per_pixel();
        let source_x = (x - rect.left) / scale;
        let source_y = (y - rect.top) / scale;
        self.in_source(source_x, source_y).then_some(ViewPoint {
            x: source_x,
            y: source_y,
        })
    }

    fn in_source(&self, x: f64, y: f64) -> bool {
        x.is_finite()
            && y.is_finite()
            && x >= 0.0
            && y >= 0.0
            && x <= f64::from(self.source.width)
            && y <= f64::from(self.source.height)
    }

    fn clamp_pan(&mut self) {
        let scale = self.scale_points_per_pixel();
        if let Some([left, top, right, bottom]) = self.world_bounds {
            let clamp_center = |center: f64, low: f64, high: f64, half: f64| {
                if high - low < 2.0 * half {
                    (low + high) * 0.5
                } else {
                    center.clamp(low + half, high - half)
                }
            };
            let center_x = f64::from(self.source.width) * 0.5 - self.pan.x / scale;
            let center_y = f64::from(self.source.height) * 0.5 - self.pan.y / scale;
            let x = clamp_center(
                center_x,
                left,
                right,
                self.viewport.width_points / scale * 0.5,
            );
            let y = clamp_center(
                center_y,
                top,
                bottom,
                self.viewport.height_points / scale * 0.5,
            );
            self.pan = ViewPoint {
                x: (f64::from(self.source.width) * 0.5 - x) * scale,
                y: (f64::from(self.source.height) * 0.5 - y) * scale,
            };
            return;
        }
        let x_limit =
            ((f64::from(self.source.width) * scale - self.viewport.width_points) * 0.5).max(0.0);
        let y_limit =
            ((f64::from(self.source.height) * scale - self.viewport.height_points) * 0.5).max(0.0);
        self.pan.x = self.pan.x.clamp(-x_limit, x_limit);
        self.pan.y = self.pan.y.clamp(-y_limit, y_limit);
    }
}

/// The Library, scene preview and ordinary match share this presentation adapter.
/// It receives camera/texture data only and cannot access a simulation owner.
pub mod presentation {
    use super::*;
    use w2_ui::{self as ui, Color32, Rect, Response, TextureHandle, TextureOptions};

    pub struct CameraCanvas {
        pub response: Response,
        pub image_rect: Rect,
    }

    #[derive(Clone, Default)]
    struct Samplers(std::collections::BTreeMap<ui::TextureId, TextureOptions>);

    pub fn controls(
        ui: &mut ui::Ui,
        camera: &mut ViewerCamera,
        fit_label: &str,
        mode_labels: [&str; 2],
    ) {
        ui.horizontal_wrapped(|ui| {
            let fit = ui.button(fit_label);
            if fit.clicked() {
                camera.fit();
            }
            scroll_focus(&fit);
            let pixel = ui.button("1× pixels");
            if pixel.clicked() {
                camera.set_pixel_scale(1.0);
            }
            scroll_focus(&pixel);
            let mut mode = camera.mode();
            for (value, label) in [ScalingMode::Classic, ScalingMode::Adaptive]
                .into_iter()
                .zip(mode_labels)
            {
                let response = ui.selectable_value(&mut mode, value, label);
                scroll_focus(&response);
            }
            camera.set_mode(mode);
        });
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Pixel scale");
            let mut scale = camera.physical_scale();
            ui.spacing_mut().slider_width = (ui.available_width() - 60.0).clamp(20.0, 160.0);
            let slider = ui.add(ui::Slider::new(&mut scale, MIN_PIXEL_SCALE..=camera.max_physical_scale())
                .clamping(ui::SliderClamping::Edits)
                .logarithmic(true)).labelled_by(label.id)
                .on_hover_text("Physical pixels per world/image pixel. Fit can show the whole image below this range.");
            if slider.changed() { camera.set_pixel_scale(scale); }
            scroll_focus(&slider);
        });
        let native = ui.ctx().native_pixels_per_point().unwrap_or(1.0);
        ui.add(
            ui::Label::new(format!(
                "Display scale: {:.0}% · Pixel scale: {:.2}×",
                native * 100.0,
                camera.physical_scale()
            ))
            .wrap(),
        );
    }

    pub fn canvas(
        ui: &mut ui::Ui,
        camera: &mut ViewerCamera,
        size: ui::Vec2,
        label: &str,
        background: Color32,
    ) -> CameraCanvas {
        canvas_with_focus(ui, camera, size, label, background, true, true)
    }

    /// Immersive gameplay owns one named world focus target. Its camera keeps
    /// pointer pan/zoom without advertising a competing keyboard/AT stop.
    /// Without `drag_pan` a drag leaves the camera alone (edge scrolling
    /// moves it instead).
    pub fn canvas_with_focus(
        ui: &mut ui::Ui,
        camera: &mut ViewerCamera,
        size: ui::Vec2,
        label: &str,
        background: Color32,
        keyboard_focus: bool,
        drag_pan: bool,
    ) -> CameraCanvas {
        let (viewport, response) = ui.allocate_exact_size(
            size.max(ui::vec2(1.0, 1.0)),
            ui::Sense {
                click: true,
                drag: true,
                focusable: keyboard_focus,
            },
        );
        response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Image, true, label));
        if !keyboard_focus {
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.remove_action(ui::accesskit::Action::Focus);
                node.remove_action(ui::accesskit::Action::Click);
            });
        }
        if let Some(view) = Viewport::new(
            f64::from(viewport.width()),
            f64::from(viewport.height()),
            f64::from(ui.ctx().pixels_per_point()),
        ) && camera.viewport() != view
        {
            camera.set_viewport(view);
            ui.ctx().request_repaint();
        }
        if keyboard_focus && response.clicked() {
            response.request_focus();
        }
        if drag_pan && response.dragged() {
            let delta = response.drag_delta();
            camera.pan_by(f64::from(delta.x), f64::from(delta.y));
        }
        if response.has_focus() {
            ui.input(|input| {
                if input.modifiers == ui::Modifiers::NONE && input.focused {
                    for (key, dx, dy) in [
                        (ui::Key::ArrowLeft, 32.0, 0.0),
                        (ui::Key::ArrowRight, -32.0, 0.0),
                        (ui::Key::ArrowUp, 0.0, 32.0),
                        (ui::Key::ArrowDown, 0.0, -32.0),
                    ] {
                        if input.key_pressed(key) {
                            camera.pan_by(dx, dy);
                        }
                    }
                }
            });
        }
        if response.hovered() {
            let scroll = ui.input_mut(|input| {
                if input.modifiers.alt
                    && !input.modifiers.ctrl
                    && !input.modifiers.shift
                    && !input.modifiers.command
                {
                    let delta = input.smooth_scroll_delta.y;
                    input.smooth_scroll_delta.y = 0.0;
                    delta
                } else {
                    0.0
                }
            });
            if scroll != 0.0 {
                camera.set_pixel_scale(
                    (camera.physical_scale() * (f64::from(scroll) / 200.0).exp())
                        .clamp(MIN_PIXEL_SCALE, camera.max_physical_scale()),
                );
            }
        }
        let rect = camera.image_rect_at(ViewPoint {
            x: f64::from(viewport.left()),
            y: f64::from(viewport.top()),
        });
        let image_rect = Rect::from_min_size(
            ui::pos2(rect.left as f32, rect.top as f32),
            ui::vec2(rect.width as f32, rect.height as f32),
        );
        let painter = ui
            .painter()
            .with_clip_rect(viewport.intersect(ui.clip_rect()));
        painter.rect_filled(viewport, 0.0, background);
        if response.has_focus() {
            painter.rect_stroke(
                viewport,
                0.0,
                ui.visuals().selection.stroke,
                ui::StrokeKind::Inside,
            );
            scroll_focus(&response);
        }
        CameraCanvas {
            response,
            image_rect,
        }
    }

    pub fn texture_options(camera: &ViewerCamera) -> TextureOptions {
        match camera.sampling() {
            // Sharp equals nearest at whole scales and keeps texels even otherwise.
            Sampling::Nearest => TextureOptions::SHARP,
            Sampling::Linear => TextureOptions::LINEAR,
        }
    }

    ///The pinned texture manager keeps allocation options after set/partial
    ///updates. Camera sampling tracks the actually submitted options instead.
    pub fn submitted_texture_options(
        ctx: &ui::Context,
        texture: &TextureHandle,
    ) -> Option<TextureOptions> {
        let allocated = {
            let textures = ctx.tex_manager();
            let manager = textures.read();
            manager.meta(texture.id()).map(|meta| meta.options)
        }?;
        ctx.data(|data| {
            data.get_temp::<Samplers>(ui::Id::new("presentation-camera-samplers"))
                .and_then(|samplers| samplers.0.get(&texture.id()).copied())
        })
        .or(Some(allocated))
    }

    /// Carry changed sampler options with one retained texel, never a full reupload.
    pub fn update_sampling(
        ctx: &ui::Context,
        texture: &mut TextureHandle,
        first_pixel: Color32,
        camera: &ViewerCamera,
    ) {
        let options = texture_options(camera);
        // Pinned epaint metadata retains allocation options after updates.
        // Track submitted sampler choices and prune freed texture identities.
        let allocated: std::collections::BTreeMap<_, _> = ctx
            .tex_manager()
            .read()
            .allocated()
            .map(|(id, meta)| (*id, meta.options))
            .collect();
        let current = ctx.data_mut(|data| {
            let state = data
                .get_temp_mut_or_default::<Samplers>(ui::Id::new("presentation-camera-samplers"));
            state.0.retain(|id, _| allocated.contains_key(id));
            let previous = state.0.insert(texture.id(), options);
            previous.or_else(|| allocated.get(&texture.id()).copied())
        });
        if current != Some(options) {
            texture.set_partial(
                [0, 0],
                ui::ColorImage::new([1, 1], vec![first_pixel]),
                options,
            );
        }
    }

    fn scroll_focus(response: &Response) {
        if response.gained_focus()
            || (response.has_focus() && !response.interact_rect.contains_rect(response.rect))
        {
            response.scroll_to_me(Some(ui::Align::Center));
        }
    }
}
