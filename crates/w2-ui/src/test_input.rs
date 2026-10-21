//! Synthetic input frames and output queries shared by the unit tests.
use crate::*;

/// One frame of `events` on a 400x240 logical screen.
pub(crate) fn raw(events: Vec<Event>) -> RawInput {
    raw_sized(vec2(400.0, 240.0), events)
}

/// One frame of `events` on a logical screen of `size`.
pub(crate) fn raw_sized(size: Vec2, events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..RawInput::default()
    }
}

pub(crate) fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// An unmodified key press.
pub(crate) fn press(key: Key) -> Event {
    self::key(key, Modifiers::NONE)
}

/// An unmodified primary-button press or release at `pos`.
pub(crate) fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Move to `pos`, then press and release the primary button there.
pub(crate) fn click(pos: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        button(pos, true),
        button(pos, false),
    ]
}

/// Hover `pos`, then turn the wheel by `delta_y` points.
pub(crate) fn wheel_at(pos: Pos2, delta_y: f32) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, delta_y),
            modifiers: Modifiers::NONE,
            phase: TouchPhase::Move,
        },
    ]
}

/// An assistive-technology action addressed to `node`.
pub(crate) fn action(
    node: accesskit::NodeId,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) -> Event {
    Event::AccessKitActionRequest(accesskit::ActionRequest {
        action,
        target_tree: accesskit::TreeId::ROOT,
        target_node: node,
        data,
    })
}

/// The semantic node published for `id`.
pub(crate) fn node(output: &FullOutput, id: Id) -> &accesskit::Node {
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    &tree
        .nodes
        .iter()
        .find(|(node, _)| *node == id.accesskit_id())
        .unwrap()
        .1
}

/// The semantic node, and its id, whose accessible label is `label`.
pub(crate) fn labeled<'a>(
    output: &'a FullOutput,
    label: &str,
) -> (accesskit::NodeId, &'a accesskit::Node) {
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    let (id, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some(label))
        .unwrap();
    (*id, node)
}

pub(crate) fn toggled(on: bool) -> accesskit::Toggled {
    if on {
        accesskit::Toggled::True
    } else {
        accesskit::Toggled::False
    }
}

/// Painted text shapes in paint order.
pub(crate) fn texts(output: &FullOutput) -> Vec<&TextShape> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// The painted shape and text whose galley spells exactly `value`.
pub(crate) fn text_shape<'a>(
    output: &'a FullOutput,
    value: &str,
) -> (&'a ClippedShape, &'a TextShape) {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == value => Some((shape, text)),
            _ => None,
        })
        .unwrap()
}

/// Rectangles painted with `fill`, in paint order.
pub(crate) fn filled_rects(output: &FullOutput, fill: Color32) -> Vec<Rect> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect()
}

/// Paint-order index of the rectangle covering exactly `rect`.
pub(crate) fn rect_index(output: &FullOutput, rect: Rect) -> (usize, &RectShape) {
    output
        .shapes
        .iter()
        .enumerate()
        .find_map(|(index, clipped)| match &clipped.shape {
            Shape::Rect(shape) if shape.rect == rect => Some((index, shape)),
            _ => None,
        })
        .unwrap()
}

/// The top of the first vertical line segment, which is an editor's caret.
pub(crate) fn caret_top(output: &FullOutput) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::LineSegment { points, .. } if points[0].x == points[1].x => Some(points[0]),
            _ => None,
        })
        .unwrap()
}

/// A layouter that sets all of `text` in one `format`, wrapped to its width.
pub(crate) fn single_format(
    format: TextFormat,
) -> impl FnMut(&Ui, &dyn TextBuffer, f32) -> std::sync::Arc<Galley> {
    move |ui, buffer, width| {
        let mut job = LayoutJob::default();
        job.wrap.max_width = width;
        job.append(buffer.as_str(), 0.0, format.clone());
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }
}
