//! Native event loop and GPU presentation. This layer owns no gameplay rules.
use crate::*;
mod file_dialog;
mod icon;
pub use file_dialog::show_error_dialog;
#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
use accesskit_winit::Adapter as NativeAccessibilityAdapter;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
pub use wgpu;
#[cfg(windows)]
use windows::Adapter as NativeAccessibilityAdapter;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key as NativeKey, NamedKey},
    window::{CursorGrabMode, Window, WindowId},
};
pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Clone, Debug)]
pub struct ViewportBuilder {
    pub title: String,
    pub inner_size: [f32; 2],
    pub min_inner_size: [f32; 2],
    pub maximized: bool,
}
impl Default for ViewportBuilder {
    fn default() -> Self {
        Self {
            title: "OpenCan".to_owned(),
            inner_size: [960.0, 720.0],
            min_inner_size: [480.0, 360.0],
            maximized: false,
        }
    }
}
impl ViewportBuilder {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn with_inner_size(mut self, size: [f32; 2]) -> Self {
        self.inner_size = size;
        self
    }
    pub fn with_min_inner_size(mut self, size: [f32; 2]) -> Self {
        self.min_inner_size = size;
        self
    }
    pub fn with_maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub enum Renderer {
    #[default]
    Wgpu,
}
#[derive(Default)]
pub struct NativeOptions {
    pub viewport: ViewportBuilder,
    pub renderer: Renderer,
}
/// Current native window geometry in logical points.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WindowGeometry {
    pub inner_size: [u32; 2],
    pub maximized: bool,
    pub fullscreen: bool,
    pub minimized: bool,
}
pub struct Frame {
    pub(crate) render: Arc<crate::gpu::RenderState>,
    window: WindowGeometry,
}
impl Frame {
    pub fn window_geometry(&self) -> WindowGeometry {
        self.window
    }
}
pub struct CreationContext {
    pub ui_ctx: Context,
    pub wgpu_render_state: Option<Arc<crate::gpu::RenderState>>,
}
pub trait App {
    fn raw_input_hook(&mut self, _ctx: &Context, _input: &mut RawInput) {}
    fn logic(&mut self, _ctx: &Context, _frame: &mut Frame) {}
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame);
}
pub type AppCreator = Box<dyn FnOnce(&CreationContext) -> Result<Box<dyn App>>>;
struct Host {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    application_id: String,
    options: NativeOptions,
    creator: Option<AppCreator>,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    instance: Option<wgpu::Instance>,
    config: Option<wgpu::SurfaceConfiguration>,
    frame: Option<Frame>,
    app: Option<Box<dyn App>>,
    ctx: Context,
    input: RawInput,
    proxy: EventLoopProxy<accesskit_winit::Event>,
    adapter: Option<NativeAccessibilityAdapter>,
    started: Instant,
    next_redraw: Instant,
    error: Option<String>,
    last_physical_pointer: Pos2,
    pointer_present: bool,
    modifiers: Modifiers,
    occluded: bool,
    clipboard: Option<arboard::Clipboard>,
    file_dialog: file_dialog::FileDialog,
    /// Last pointer role applied to the current window; None forces a reapply.
    cursor: Option<CursorIcon>,
    /// The app wants the pointer kept inside the window.
    confine: bool,
    /// The confinement last applied; the window holds it only while focused.
    confined: bool,
    focused: bool,
}
/// Confine the pointer to `window` when `want`, else free it. A platform that
/// refuses keeps the pointer free; that is not retried until `want` changes.
fn apply_confine(window: Option<&Window>, want: bool, confined: &mut bool) {
    if want == *confined {
        return;
    }
    if let Some(window) = window {
        let mode = if want {
            CursorGrabMode::Confined
        } else {
            CursorGrabMode::None
        };
        let _ = window.set_cursor_grab(mode);
    }
    *confined = want;
}
/// Native pointer for a semantic role; None hides the OS pointer.
fn native_cursor(icon: CursorIcon) -> Option<winit::window::CursorIcon> {
    match icon {
        CursorIcon::Default => Some(winit::window::CursorIcon::Default),
        CursorIcon::Text => Some(winit::window::CursorIcon::Text),
        CursorIcon::Move => Some(winit::window::CursorIcon::Move),
        CursorIcon::Wait => Some(winit::window::CursorIcon::Wait),
        CursorIcon::Hidden => None,
    }
}
pub fn run_native(application_id: &str, options: NativeOptions, creator: AppCreator) -> Result {
    let event_loop = EventLoop::<accesskit_winit::Event>::with_user_event().build()?;
    let mut host = Host {
        application_id: application_id.to_owned(),
        cursor: None,
        confine: false,
        confined: false,
        focused: true,
        options,
        creator: Some(creator),
        window: None,
        surface: None,
        instance: None,
        config: None,
        frame: None,
        app: None,
        ctx: Context::default(),
        input: RawInput::default(),
        proxy: event_loop.create_proxy(),
        adapter: None,
        started: Instant::now(),
        next_redraw: Instant::now(),
        error: None,
        last_physical_pointer: Pos2::ZERO,
        pointer_present: false,
        modifiers: Modifiers::NONE,
        occluded: false,
        clipboard: arboard::Clipboard::new().ok(),
        file_dialog: Default::default(),
    };
    #[cfg(windows)]
    windows::run(event_loop, &mut host)?;
    #[cfg(not(windows))]
    event_loop.run_app(&mut host)?;
    if let Some(error) = host.error {
        return Err(error.into());
    }
    Ok(())
}
impl Host {
    fn initialize(&mut self, event_loop: &ActiveEventLoop) -> Result {
        let viewport = &self.options.viewport;
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut attributes = Window::default_attributes()
            .with_title(&viewport.title)
            .with_window_icon(
                winit::window::Icon::from_rgba(icon::rgba(), icon::SIZE, icon::SIZE).ok(),
            )
            .with_visible(false)
            .with_maximized(viewport.maximized)
            .with_inner_size(LogicalSize::new(
                viewport.inner_size[0],
                viewport.inner_size[1],
            ))
            .with_min_inner_size(LogicalSize::new(
                viewport.min_inner_size[0],
                viewport.min_inner_size[1],
            ));
        #[cfg(target_os = "linux")]
        if !self.application_id.is_empty() {
            use winit::platform::{
                wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11,
            };
            attributes = WindowAttributesExtX11::with_name(
                attributes,
                self.application_id.as_str(),
                self.application_id.as_str(),
            );
            attributes = WindowAttributesExtWayland::with_name(
                attributes,
                self.application_id.as_str(),
                self.application_id.as_str(),
            );
        }
        let window = Arc::new(event_loop.create_window(attributes)?);
        let adapter = NativeAccessibilityAdapter::with_event_loop_proxy(
            event_loop,
            &window,
            self.proxy.clone(),
        );
        let instance = crate::gpu::new_instance();
        let surface = instance.create_surface(Arc::clone(&window))?;
        let render = Arc::new(
            pollster::block_on(crate::gpu::RenderState::create(&instance, Some(&surface)))
                .map_err(|e| format!("GPU initialization failed: {e}"))?,
        );
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: render.target_format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
        };
        surface.configure(&render.device, &config);
        self.ctx.set_pixels_per_point(window.scale_factor() as f32);
        self.ctx.set_ui_scale_policy(UiScalePolicy::Automatic);
        self.ctx.begin_ui_scale_surface([size.width, size.height]);
        self.ctx.enable_accesskit();
        self.app = Some(self
            .creator
            .take()
            .ok_or("The native app was already initialized")?(
            &CreationContext {
                ui_ctx: self.ctx.clone(),
                wgpu_render_state: Some(render.clone()),
            },
        )?);
        self.input.max_texture_side =
            Some(render.device.limits().max_texture_dimension_2d as usize);
        self.frame = Some(Frame {
            render,
            window: window_geometry(&window),
        });
        self.config = Some(config);
        self.surface = Some(surface);
        self.instance = Some(instance);
        self.window = Some(window.clone());
        self.cursor = None;
        self.adapter = Some(adapter);
        window.set_ime_allowed(true);
        window.set_visible(true);
        window.request_redraw();
        Ok(())
    }
    fn resize(&mut self) {
        if let (Some(window), Some(surface), Some(config), Some(frame)) =
            (&self.window, &self.surface, &mut self.config, &self.frame)
        {
            let size = window.inner_size();
            if size.width > 0 && size.height > 0 {
                config.width = size.width;
                config.height = size.height;
                surface.configure(&frame.render.device, config);
            }
        }
    }
    fn redraw(&mut self, event_loop: &ActiveEventLoop) -> Result {
        let Some(window) = self.window.clone() else {
            return Ok(());
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 || self.occluded {
            return Ok(());
        }
        let previous_ppp = self.ctx.pixels_per_point();
        self.ctx.begin_ui_scale_surface([size.width, size.height]);
        let ppp = self.ctx.pixels_per_point();
        let mut input = self.input.take();
        input.file_dialog = self.file_dialog.poll();
        crate::scale::reproject_queued_pointer_input(&mut input, previous_ppp, ppp);
        if self.pointer_present {
            input.events.push(Event::PointerMoved(logical_pointer(
                self.last_physical_pointer,
                ppp,
            )));
        }
        input.screen_rect = Some(Rect::from_min_size(
            Pos2::ZERO,
            vec2(size.width as f32 / ppp, size.height as f32 / ppp),
        ));
        input.time = Some(self.started.elapsed().as_secs_f64());
        input.modifiers = self.modifiers;
        let viewport = input.viewports.entry(ViewportId::ROOT).or_default();
        viewport.focused = Some(input.focused);
        viewport.minimized = window.is_minimized();
        viewport.occluded = Some(self.occluded);
        viewport.visible = window.is_visible();
        viewport.native_pixels_per_point = Some(window.scale_factor() as f32);
        let Some(app) = self.app.as_mut() else {
            return Ok(());
        };
        let Some(frame) = self.frame.as_mut() else {
            return Ok(());
        };
        frame.window = window_geometry(&window);
        app.raw_input_hook(&self.ctx, &mut input);
        // Native input becomes visible to logic before the presentation pass.
        // Fixed-step game time remains with the installed runtime.
        let mut logic_pending = true;
        let mut output = self.ctx.run_ui(input, |ui| {
            if logic_pending {
                app.logic(&self.ctx, frame);
                logic_pending = false;
            }
            app.ui(ui, frame);
        });
        let cursor = output.platform_output.cursor_icon;
        if self.cursor != Some(cursor) {
            // Apply once per change so modal/focus transitions restore the
            // arrow without re-sending an unchanged pointer every frame.
            match native_cursor(cursor) {
                Some(native) => {
                    window.set_cursor(native);
                    window.set_cursor_visible(true);
                }
                None => window.set_cursor_visible(false),
            }
            self.cursor = Some(cursor);
        }
        if !output.platform_output.copied_text.is_empty()
            && let Some(clipboard) = &mut self.clipboard
        {
            let _ = clipboard.set_text(&output.platform_output.copied_text);
        }
        if let (Some(adapter), Some(mut update)) = (
            &mut self.adapter,
            output.platform_output.accesskit_update.take(),
        ) {
            // Toolkit bounds use logical UI coordinates. Apply device scaling
            // once at the native tree root, including the user's UI zoom.
            if let Some(tree) = &update.tree
                && let Some((_, root)) = update.nodes.iter_mut().find(|(id, _)| *id == tree.root)
            {
                root.set_transform(accesskit::Affine::scale(f64::from(ppp)));
            }
            adapter.update_if_active(|| update);
        }
        let viewport = output
            .viewport_output
            .remove(&ViewportId::ROOT)
            .unwrap_or_default();
        for command in viewport.commands {
            match command {
                ViewportCommand::Close => event_loop.exit(),
                ViewportCommand::Title(title) => window.set_title(&title),
                ViewportCommand::InnerSize(size) => {
                    let _ = window.request_inner_size(LogicalSize::new(size.x, size.y));
                }
                ViewportCommand::Fullscreen(value) => window
                    .set_fullscreen(value.then_some(winit::window::Fullscreen::Borderless(None))),
                ViewportCommand::PickFile(request) => self.file_dialog.open(&window, request),
                ViewportCommand::PickFolder(request) => {
                    self.file_dialog.open_folder(&window, request)
                }
                ViewportCommand::ConfineCursor(confine) => self.confine = confine,
            }
        }
        apply_confine(
            Some(&window),
            self.confine && self.focused,
            &mut self.confined,
        );
        let render = &frame.render;
        let mut renderer = render.renderer.write();
        renderer.update_textures(
            &render.device,
            &render.queue,
            std::mem::take(&mut output.textures_delta.set)
                .into_iter()
                .flat_map(|(id, patches)| patches.into_iter().map(move |patch| (id, patch))),
        );
        let surface = self
            .surface
            .as_ref()
            .ok_or("The native GPU surface is absent")?;
        let surface_result = surface.get_current_texture();
        if !matches!(
            &surface_result,
            wgpu::CurrentSurfaceTexture::Success(_) | wgpu::CurrentSurfaceTexture::Suboptimal(_)
        ) {
            // Uploads have been applied, but this frame will never reference
            // its retired textures. Release them even when the surface skips
            // presentation so repeated resizes/timeouts cannot leak images.
            for id in std::mem::take(&mut output.textures_delta.free) {
                renderer.free_texture(&id);
            }
        }
        let surface_frame = match surface_result {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated => {
                drop(renderer);
                self.resize();
                window.request_redraw();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                drop(renderer);
                let instance = self
                    .instance
                    .as_ref()
                    .ok_or("The graphics instance is absent")?;
                self.surface = Some(instance.create_surface(window.clone())?);
                self.resize();
                window.request_redraw();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                drop(renderer);
                window.request_redraw();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                drop(renderer);
                return Err("The graphics surface failed validation".into());
            }
        };
        let screen = crate::gpu::ScreenDescriptor {
            size_in_pixels: [size.width, size.height],
            pixels_per_point: ppp,
        };
        let mut encoder = render.device.create_command_encoder(&Default::default());
        renderer.update_buffers(&render.device, &render.queue, &output.shapes, &screen);
        {
            let view = surface_frame.texture.create_view(&Default::default());
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Worms 2 native frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            renderer.render(&mut pass.forget_lifetime());
        }
        render.queue.submit([encoder.finish()]);
        render.queue.present(surface_frame);
        for id in output.textures_delta.free {
            renderer.free_texture(&id);
        }
        self.next_redraw = Instant::now() + viewport.repaint_delay.min(Duration::from_secs(1));
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_redraw));
        Ok(())
    }
}
impl ApplicationHandler<accesskit_winit::Event> for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(error) = self.initialize(event_loop)
        {
            self.error = Some(error.to_string());
            event_loop.exit();
        }
    }
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: accesskit_winit::Event) {
        match event.window_event {
            accesskit_winit::WindowEvent::ActionRequested(request) => self
                .input
                .events
                .push(Event::AccessKitActionRequest(request)),
            accesskit_winit::WindowEvent::InitialTreeRequested => self.ctx.enable_accesskit(),
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(window) = &self.window else {
            return;
        };
        if window.id() != id {
            return;
        }
        if let Some(adapter) = &mut self.adapter {
            adapter.process_event(window, &event);
        }
        match event {
            WindowEvent::CloseRequested => {
                self.input.focused = false;
                if let Some(app) = &mut self.app {
                    app.raw_input_hook(&self.ctx, &mut self.input);
                }
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.redraw(event_loop) {
                    self.error = Some(error.to_string());
                    event_loop.exit();
                }
                return;
            }
            WindowEvent::Resized(_) => self.resize(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.ctx.set_pixels_per_point(scale_factor as f32);
                self.resize();
            }
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                apply_confine(
                    self.window.as_deref(),
                    self.confine && focused,
                    &mut self.confined,
                );
                availability_event(
                    self.app.as_deref_mut(),
                    &self.ctx,
                    &mut self.input,
                    Some(focused),
                    None,
                );
            }
            WindowEvent::Occluded(value) => {
                self.occluded = value;
                availability_event(
                    self.app.as_deref_mut(),
                    &self.ctx,
                    &mut self.input,
                    None,
                    Some(value),
                );
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.last_physical_pointer = pos2(position.x as f32, position.y as f32);
                self.pointer_present = true;
                self.input.events.push(Event::PointerMoved(logical_pointer(
                    self.last_physical_pointer,
                    self.ctx.pixels_per_point(),
                )));
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer_present = false;
                self.input.events.push(Event::PointerGone);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.modifiers = Modifiers {
                    alt: state.alt_key(),
                    ctrl: state.control_key(),
                    shift: state.shift_key(),
                    mac_cmd: cfg!(target_os = "macos") && state.super_key(),
                    command: if cfg!(target_os = "macos") {
                        state.super_key()
                    } else {
                        state.control_key()
                    },
                };
                self.input.modifiers = self.modifiers;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let key = native_key(&event.logical_key);
                if event.state == ElementState::Pressed && self.modifiers.command {
                    match key {
                        Some(Key::C) => self.input.events.push(Event::Copy),
                        Some(Key::X) => self.input.events.push(Event::Cut),
                        Some(Key::V) => {
                            if let Some(clipboard) = &mut self.clipboard
                                && let Ok(text) = clipboard.get_text()
                            {
                                self.input.events.push(Event::Paste(text));
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(key) = key {
                    self.input.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed: event.state == ElementState::Pressed,
                        repeat: event.repeat,
                        modifiers: self.modifiers,
                    });
                }
                if event.state == ElementState::Pressed
                    && !self.modifiers.ctrl
                    && !self.modifiers.command
                    && !self.modifiers.alt
                    && let Some(text) = event.text
                    && !text.chars().any(char::is_control)
                {
                    self.input.events.push(Event::Text(text.to_string()));
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => Some(PointerButton::Primary),
                    MouseButton::Right => Some(PointerButton::Secondary),
                    MouseButton::Middle => Some(PointerButton::Middle),
                    MouseButton::Back => Some(PointerButton::Extra1),
                    MouseButton::Forward => Some(PointerButton::Extra2),
                    _ => None,
                };
                if let Some(button) = button {
                    self.input.events.push(Event::PointerButton {
                        pos: logical_pointer(
                            self.last_physical_pointer,
                            self.ctx.pixels_per_point(),
                        ),
                        button,
                        pressed: state == ElementState::Pressed,
                        modifiers: self.modifiers,
                    });
                }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let (unit, delta) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (MouseWheelUnit::Line, vec2(x, y)),
                    MouseScrollDelta::PixelDelta(p) => (
                        MouseWheelUnit::Point,
                        vec2(
                            p.x as f32 / self.ctx.pixels_per_point(),
                            p.y as f32 / self.ctx.pixels_per_point(),
                        ),
                    ),
                };
                let phase = match phase {
                    winit::event::TouchPhase::Started => TouchPhase::Start,
                    winit::event::TouchPhase::Moved => TouchPhase::Move,
                    winit::event::TouchPhase::Ended => TouchPhase::End,
                    winit::event::TouchPhase::Cancelled => TouchPhase::Cancel,
                };
                self.input.events.push(Event::MouseWheel {
                    unit,
                    delta,
                    modifiers: self.modifiers,
                    phase,
                });
            }
            WindowEvent::Ime(ime) => {
                let ime = match ime {
                    winit::event::Ime::Enabled => ImeEvent::Enabled,
                    winit::event::Ime::Preedit(text, cursor) => native_preedit(text, cursor),
                    winit::event::Ime::Commit(text) => ImeEvent::Commit(text),
                    winit::event::Ime::Disabled => ImeEvent::Disabled,
                };
                self.input.events.push(Event::Ime(ime));
            }
            _ => {}
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
    /// Raw mouse motion, so a game can keep reading the mouse while the
    /// pointer rests at a window edge. Only while focused and the pointer is
    /// over or held in the window, so moving elsewhere is not activity here.
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let DeviceEvent::MouseMotion { delta: (x, y) } = event else {
            return;
        };
        if !self.focused || !(self.confined || self.pointer_present) {
            return;
        }
        let delta = vec2(x as f32, y as f32);
        // Several arrive per frame; one summed event carries them.
        match self.input.events.last_mut() {
            Some(Event::MouseMotion(sum)) => *sum += delta,
            _ => self.input.events.push(Event::MouseMotion(delta)),
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.occluded
            || self.window.as_ref().is_some_and(|window| {
                let size = window.inner_size();
                size.width == 0 || size.height == 0
            })
        {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        if Instant::now() >= self.next_redraw
            && !self.occluded
            && let Some(window) = &self.window
        {
            window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            self.next_redraw
                .max(Instant::now() + Duration::from_millis(1)),
        ));
    }
}
fn availability_event(
    app: Option<&mut (dyn App + 'static)>,
    context: &Context,
    input: &mut RawInput,
    focused: Option<bool>,
    occluded: Option<bool>,
) {
    let viewport = input.viewports.entry(ViewportId::ROOT).or_default();
    if let Some(focused) = focused {
        input.focused = focused;
        viewport.focused = Some(focused);
        input.events.push(Event::WindowFocused(focused));
    }
    if let Some(occluded) = occluded {
        viewport.occluded = Some(occluded);
    }
    // A hidden window may never paint this state before it regains focus.
    // Deliver ownership loss now, so buffered releases cannot fire on return.
    if (focused == Some(false) || occluded == Some(true))
        && let Some(app) = app
    {
        app.raw_input_hook(context, input);
    }
}
fn window_geometry(window: &Window) -> WindowGeometry {
    let scale = window.scale_factor();
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let physical = window.inner_size();
    let width = (f64::from(physical.width) / scale)
        .round()
        .clamp(0.0, f64::from(u32::MAX)) as u32;
    let height = (f64::from(physical.height) / scale)
        .round()
        .clamp(0.0, f64::from(u32::MAX)) as u32;
    WindowGeometry {
        inner_size: [width, height],
        maximized: window.is_maximized(),
        fullscreen: window.fullscreen().is_some(),
        minimized: window.is_minimized().unwrap_or(false),
    }
}
fn logical_pointer(physical: Pos2, pixels_per_point: f32) -> Pos2 {
    pos2(physical.x / pixels_per_point, physical.y / pixels_per_point)
}
fn native_preedit(text: String, cursor: Option<(usize, usize)>) -> ImeEvent {
    let active_range_chars = cursor.and_then(|(start, end)| {
        if start > end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            return None;
        }
        Some(text[..start].chars().count()..text[..end].chars().count())
    });
    ImeEvent::Preedit {
        text,
        active_range_chars,
    }
}
fn native_key(key: &NativeKey) -> Option<Key> {
    match key {
        NativeKey::Character(text) if text.as_str() == " " => Some(Key::Space),
        NativeKey::Character(text) => Key::from_name(text),
        NativeKey::Named(name) => Some(match name {
            NamedKey::ArrowLeft => Key::ArrowLeft,
            NamedKey::ArrowRight => Key::ArrowRight,
            NamedKey::ArrowUp => Key::ArrowUp,
            NamedKey::ArrowDown => Key::ArrowDown,
            NamedKey::Escape => Key::Escape,
            NamedKey::Tab => Key::Tab,
            NamedKey::Enter => Key::Enter,
            NamedKey::Space => Key::Space,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete,
            NamedKey::Insert => Key::Insert,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::F1 => Key::F1,
            NamedKey::F2 => Key::F2,
            NamedKey::F3 => Key::F3,
            NamedKey::F4 => Key::F4,
            NamedKey::F5 => Key::F5,
            NamedKey::F6 => Key::F6,
            NamedKey::F7 => Key::F7,
            NamedKey::F8 => Key::F8,
            NamedKey::F9 => Key::F9,
            NamedKey::F10 => Key::F10,
            NamedKey::F11 => Key::F11,
            NamedKey::F12 => Key::F12,
            NamedKey::F13 => Key::F13,
            NamedKey::F14 => Key::F14,
            NamedKey::F15 => Key::F15,
            NamedKey::F16 => Key::F16,
            NamedKey::F17 => Key::F17,
            NamedKey::F18 => Key::F18,
            NamedKey::F19 => Key::F19,
            NamedKey::F20 => Key::F20,
            _ => return None,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_semantic_cursor_role_maps_to_one_native_pointer_or_hides_it() {
        assert_eq!(
            native_cursor(CursorIcon::Default),
            Some(winit::window::CursorIcon::Default)
        );
        assert_eq!(
            native_cursor(CursorIcon::Text),
            Some(winit::window::CursorIcon::Text)
        );
        assert_eq!(
            native_cursor(CursorIcon::Wait),
            Some(winit::window::CursorIcon::Wait)
        );
        assert_eq!(
            native_cursor(CursorIcon::Move),
            Some(winit::window::CursorIcon::Move)
        );
        assert_eq!(native_cursor(CursorIcon::Hidden), None);
    }
    #[test]
    fn availability_loss_reaches_input_owner_without_a_redraw() {
        struct Probe(Vec<bool>);
        impl App for Probe {
            fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
                self.0
                    .push(input.focused && input.viewport().occluded != Some(true));
            }
            fn ui(&mut self, _: &mut Ui, _: &mut Frame) {
                panic!("no redraw expected");
            }
        }
        let context = Context::default();
        let frame = context.cumulative_frame_nr();
        let mut input = RawInput::default();
        let mut app = Probe(vec![]);
        availability_event(Some(&mut app), &context, &mut input, Some(false), None);
        assert_eq!(app.0, [false]);
        availability_event(Some(&mut app), &context, &mut input, Some(true), None);
        availability_event(Some(&mut app), &context, &mut input, None, Some(true));
        assert_eq!(app.0, [false, false]);
        availability_event(Some(&mut app), &context, &mut input, None, Some(false));
        assert!(input.focused, "uncovering preserves actual logical focus");
        assert_eq!(input.viewport().occluded, Some(false));
        assert_eq!(context.cumulative_frame_nr(), frame);
    }
    #[test]
    fn native_composition_cursor_converts_byte_offsets_to_unicode_characters() {
        let ImeEvent::Preedit {
            text,
            active_range_chars,
        } = native_preedit("é日本".to_owned(), Some((2, 5)))
        else {
            panic!("preedit");
        };
        assert_eq!(text, "é日本");
        assert_eq!(active_range_chars, Some(1..2));
        let ImeEvent::Preedit {
            active_range_chars, ..
        } = native_preedit("日本".to_owned(), Some((1, 3)))
        else {
            panic!("preedit");
        };
        assert!(active_range_chars.is_none());
    }
    #[test]
    fn maps_native_navigation_and_printable_keys() {
        assert_eq!(
            native_key(&NativeKey::Named(NamedKey::ArrowLeft)),
            Some(Key::ArrowLeft)
        );
        assert_eq!(native_key(&NativeKey::Character("a".into())), Some(Key::A));
        assert_eq!(
            native_key(&NativeKey::Character(" ".into())),
            Some(Key::Space)
        );
        assert_eq!(
            native_key(&NativeKey::Named(NamedKey::Space)),
            Some(Key::Space)
        );
        assert_eq!(native_key(&NativeKey::Named(NamedKey::F2)), Some(Key::F2));
        assert_eq!(native_key(&NativeKey::Named(NamedKey::F20)), Some(Key::F20));
        assert_eq!(
            native_key(&NativeKey::Character("+".into())),
            Some(Key::Plus)
        );
    }
}
