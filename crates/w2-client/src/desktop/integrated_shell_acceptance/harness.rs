//! Drives real raw input and reads actual focus, semantic names and paint bounds.
use super::*;
use crate::desktop::frontend_ui::tests::{Harness as Root, key_events as keys};

#[derive(Clone, Copy)]
pub(super) enum Route {
    Keyboard,
    Controller,
}

pub(super) struct Frame {
    pub focus: Option<ui::Id>,
    info: Option<ui::WidgetInfo>,
    response: Option<ui::Response>,
    tree: ui::accesskit::TreeUpdate,
    viewport: ui::Rect,
    labels: Vec<(String, ui::Rect, ui::Rect)>,
}

impl Frame {
    fn named(&self, label: &str) -> bool {
        if self.info.as_ref().and_then(|info| info.label.as_deref()) == Some(label) {
            return true;
        }
        let Some((_, node)) = self
            .tree
            .nodes
            .iter()
            .find(|(id, _)| *id == self.tree.focus)
        else {
            return false;
        };
        node.label() == Some(label)
            || node.labelled_by().iter().any(|label_id| {
                self.tree
                    .nodes
                    .iter()
                    .any(|(id, node)| id == label_id && node.value() == Some(label))
            })
    }

    /// The focused control's semantic name, for failure messages.
    fn focus_label(&self) -> String {
        if let Some(label) = self.info.as_ref().and_then(|info| info.label.clone()) {
            return label;
        }
        self.tree
            .nodes
            .iter()
            .find(|(id, _)| *id == self.tree.focus)
            .and_then(|(_, node)| node.label().map(str::to_owned))
            .unwrap_or_else(|| format!("{:?}", self.focus))
    }

    pub fn visible(&self) -> bool {
        self.response.as_ref().is_some_and(|response| {
            response.has_focus()
                && response.rect.is_positive()
                && self.viewport.expand(0.5).contains_rect(response.rect)
                && response
                    .interact_rect
                    .expand(0.5)
                    .contains_rect(response.rect)
        })
    }

    pub fn assert_painted(&self, text: &str) {
        let response = self.response.as_ref().expect("actual focused response");
        assert!(
            self.visible(),
            "clipped focused control {text}: {:?}",
            response.rect
        );
        assert!(
            self.labels.iter().any(|(label, bounds, clip)| {
                label == text
                    && response.rect.expand(0.5).contains_rect(*bounds)
                    && clip.expand(0.5).contains_rect(*bounds)
            }),
            "focused {text} has no completely visible painted caption; response={:?}, interaction={:?}, viewport={:?}, matching paint={:?}",
            response.rect,
            response.interact_rect,
            self.viewport,
            self.labels
                .iter()
                .filter(|(label, _, _)| label == text)
                .collect::<Vec<_>>()
        );
    }

    pub fn has_text(&self, text: &str) -> bool {
        self.labels.iter().any(|(label, _, _)| label.contains(text))
    }
}

pub(super) struct Harness {
    h: Root,
    window: ui::Vec2,
    zoom: f32,
    native_scale: f32,
    focus: Option<ui::Id>,
    info: Option<ui::WidgetInfo>,
    pub route: Route,
}

impl Harness {
    pub fn new(window: (f32, f32), zoom: f32, route: Route) -> Self {
        Self {
            h: Root::zoomed(window, zoom),
            window: ui::vec2(window.0, window.1),
            zoom,
            native_scale: 1.0,
            focus: None,
            info: None,
            route,
        }
    }

    pub fn frame(&mut self, desktop: &mut DesktopShell, events: Vec<ui::Event>) -> Frame {
        // The real normal host acknowledges queued HUD requests between UI
        // frames. Reuse that callback and its clock/engine; drawing alone must
        // not be treated as a Pause/Resume acknowledgement.
        desktop.hotseat_logic(&self.h.ctx);
        self.h.viewport = self.window / (self.zoom * self.native_scale);
        self.h.native_pixels_per_point = Some(self.native_scale);
        let output = self.h.frame(desktop, events);
        let focus = self.h.ctx.memory(|memory| memory.focused());
        let same_focus = focus == self.focus;
        if !same_focus {
            self.info = None;
        }
        for event in &output.platform_output.events {
            match event {
                ui::output::OutputEvent::FocusGained(info) => self.info = Some(info.clone()),
                ui::output::OutputEvent::ValueChanged(info)
                | ui::output::OutputEvent::TextSelectionChanged(info)
                    if same_focus && info.typ == ui::WidgetType::TextEdit =>
                {
                    self.info = Some(info.clone())
                }
                _ => {}
            }
        }
        self.focus = focus;
        let mut labels = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, clipped.clip_rect, &mut labels);
        }
        Frame {
            focus,
            info: self.info.clone(),
            response: focus.and_then(|id| self.h.ctx.read_response(id)),
            tree: self.h.tree.clone().expect("actual root semantic output"),
            viewport: self.h.ctx.content_rect(),
            labels,
        }
    }

    /// Close the native file dialog with `result`, as the host would.
    pub fn answer_file_dialog(&mut self, result: ui::FileDialogResult) {
        self.h.file_dialog = Some(result);
    }

    pub fn settle(&mut self, desktop: &mut DesktopShell) -> Frame {
        let mut frame = self.frame(desktop, vec![]);
        // Scrolling is immediate. Allow the focus-driven scroll request to
        // reach layout, then observe the resulting paint and accessibility tree.
        for _ in 0..2 {
            frame = self.frame(desktop, vec![]);
        }
        assert_eq!(self.h.ctx.zoom_factor(), self.zoom);
        assert_eq!(
            frame.viewport.size(),
            self.window / (self.zoom * self.native_scale)
        );
        frame
    }

    pub fn key(&mut self, desktop: &mut DesktopShell, key: ui::Key) {
        if matches!(self.route, Route::Controller)
            && matches!(key, ui::Key::Tab | ui::Key::Enter | ui::Key::Escape)
        {
            let button = match key {
                ui::Key::Tab => MenuButton::Down,
                ui::Key::Enter => MenuButton::South,
                ui::Key::Escape => MenuButton::East,
                _ => unreachable!(),
            };
            desktop.controller_test_events.extend([
                PadEvent::Press { id: 38, button },
                PadEvent::Release { id: 38, button },
            ]);
            self.frame(desktop, vec![]);
        } else {
            self.frame(desktop, keys(key, ui::Modifiers::NONE));
        }
        self.settle(desktop);
    }

    fn find(
        &mut self,
        desktop: &mut DesktopShell,
        description: &str,
        matches: impl Fn(&Frame) -> bool,
    ) -> Frame {
        let mut frame = self.settle(desktop);
        let mut seen = Vec::new();
        for _ in 0..128 {
            seen.push(frame.focus_label());
            if matches(&frame) {
                assert!(
                    frame.visible(),
                    "{description} is clipped at {:?}/{}x{}",
                    self.window,
                    self.zoom,
                    self.native_scale
                );
                return frame;
            }
            self.key(desktop, ui::Key::Tab);
            frame = self.settle(desktop);
        }
        seen.dedup();
        let painted: Vec<_> = frame.labels.iter().map(|(text, _, _)| text).collect();
        panic!(
            "actual root cannot focus {description} in {:?} at {:?}/{}x{}; Tab focused {seen:?}; painted {painted:?}; data message {:?}",
            desktop.shell.view(),
            self.window,
            self.zoom,
            self.native_scale,
            desktop.data_message
        );
    }

    pub fn named(&mut self, desktop: &mut DesktopShell, label: &str) -> Frame {
        self.find(desktop, label, |frame| frame.named(label))
    }

    pub fn activate(&mut self, desktop: &mut DesktopShell, label: &str) -> Frame {
        let frame = self.named(desktop, label);
        frame.assert_painted(label);
        self.key(desktop, ui::Key::Enter);
        self.settle(desktop)
    }

    pub fn replace(&mut self, desktop: &mut DesktopShell, value: &str) {
        let select_all = ui::Modifiers {
            ctrl: true,
            command: true,
            ..ui::Modifiers::NONE
        };
        self.frame(desktop, keys(ui::Key::A, select_all));
        self.frame(
            desktop,
            vec![
                ui::Event::ModifiersChanged(ui::Modifiers::NONE),
                ui::Event::Text(value.to_owned()),
            ],
        );
        self.settle(desktop);
    }
}

fn collect(
    shape: &ui::epaint::Shape,
    clip: ui::Rect,
    labels: &mut Vec<(String, ui::Rect, ui::Rect)>,
) {
    match shape {
        ui::epaint::Shape::Text(text) => labels.push((
            text.galley.text().to_owned(),
            text.visual_bounding_rect(),
            clip,
        )),
        ui::epaint::Shape::Vec(shapes) => {
            for shape in shapes {
                collect(shape, clip, labels);
            }
        }
        _ => {}
    }
}
