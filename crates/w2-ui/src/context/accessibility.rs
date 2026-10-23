//! AccessKit nodes for registered widgets and the per-pass tree update.
use super::*;

impl Context {
    pub fn accesskit_node_builder(&self, id: Id, f: impl FnOnce(&mut accesskit::Node)) {
        let mut s = lock(&self.0.frame);
        f(s.nodes
            .entry(id)
            .or_insert_with(|| accesskit::Node::new(accesskit::Role::GenericContainer)));
    }
    pub fn set_accesskit_parent(&self, child: Id, parent: Id) {
        if child == parent {
            return;
        }
        let mut frame = lock(&self.0.frame);
        frame
            .nodes
            .entry(child)
            .or_insert_with(|| accesskit::Node::new(accesskit::Role::GenericContainer));
        let node = frame
            .nodes
            .entry(parent)
            .or_insert_with(|| accesskit::Node::new(accesskit::Role::GenericContainer));
        let child = child.accesskit_id();
        if node.children().contains(&child) {
            return;
        }
        node.push_child(child);
        // A widget can be added from a Ui and again from a child Ui with the
        // same id; the latest parent owns it, as AccessKit allows only one.
        for (id, node) in frame.nodes.iter_mut() {
            if *id != parent && node.children().contains(&child) {
                let children: Vec<_> = node
                    .children()
                    .iter()
                    .copied()
                    .filter(|id| *id != child)
                    .collect();
                node.set_children(children);
            }
        }
    }
    pub fn register_widget(&self, id: Id, rect: Rect, mut info: WidgetInfo) {
        info.enabled &= self
            .read_response(id)
            .is_none_or(|response| response.enabled());
        let mut node = lock(&self.0.frame)
            .nodes
            .get(&id)
            .cloned()
            .unwrap_or_else(|| accesskit::Node::new(accesskit::Role::GenericContainer));
        node.set_role(match info.typ {
            WidgetType::Button | WidgetType::CollapsingHeader => accesskit::Role::Button,
            WidgetType::Checkbox => accesskit::Role::CheckBox,
            WidgetType::RadioButton => accesskit::Role::RadioButton,
            WidgetType::TextEdit => accesskit::Role::TextInput,
            WidgetType::Slider | WidgetType::DragValue => accesskit::Role::Slider,
            WidgetType::ComboBox => accesskit::Role::ComboBox,
            WidgetType::Image => accesskit::Role::Image,
            _ => accesskit::Role::Label,
        });
        node.set_bounds(accesskit::Rect {
            x0: rect.min.x as f64,
            y0: rect.min.y as f64,
            x1: rect.max.x as f64,
            y1: rect.max.y as f64,
        });
        if let Some(label) = info.label.clone() {
            if info.typ == WidgetType::Label {
                node.set_value(label);
            } else {
                node.set_label(label);
            }
        }
        if let Some(value) = info.current_text_value.clone() {
            node.set_value(value);
        }
        if let Some(value) = info.value {
            node.set_numeric_value(value);
        }
        if let Some(selected) = info.selected {
            node.set_toggled(if selected {
                accesskit::Toggled::True
            } else {
                accesskit::Toggled::False
            });
        }
        if !info.enabled {
            node.set_disabled();
        } else {
            node.clear_disabled();
        }
        if info.typ != WidgetType::Label {
            node.add_action(accesskit::Action::Focus);
            if info.typ != WidgetType::TextEdit {
                node.add_action(accesskit::Action::Click);
            }
        }
        let mut s = lock(&self.0.frame);
        if s.responses.get(&id).is_some_and(|r| r.clicked) {
            s.events.push(OutputEvent::Clicked(info.clone()));
        }
        if info.prev_text_value != info.current_text_value && info.prev_text_value.is_some() {
            s.events.push(OutputEvent::ValueChanged(info.clone()));
        }
        s.widget_types.insert(id, info.typ);
        s.widget_info.insert(id, info);
        s.nodes.insert(id, node);
    }
    /// The completed pass's semantic tree. Widgets without a semantic parent
    /// hang off one window root, which also takes focus when none is live.
    pub(super) fn accesskit_update(&self, s: &mut FrameState) -> accesskit::TreeUpdate {
        let root = Id::new("w2-ui-accessible-window").accesskit_id();
        let mut node = accesskit::Node::new(accesskit::Role::Window);
        // AccessKit panics on a child listed twice or a child that is not in
        // the update, so keep each child's first parent and present children.
        let present: std::collections::BTreeSet<_> =
            s.nodes.keys().map(|id| id.accesskit_id()).collect();
        let mut descendants = std::collections::BTreeSet::new();
        for node in s.nodes.values_mut() {
            let children: Vec<_> = node
                .children()
                .iter()
                .copied()
                .filter(|id| present.contains(id) && descendants.insert(*id))
                .collect();
            if children.len() != node.children().len() {
                node.set_children(children);
            }
        }
        node.set_children(
            s.nodes
                .keys()
                .map(|id| id.accesskit_id())
                .filter(|id| !descendants.contains(id))
                .collect::<Vec<_>>(),
        );
        let focus = self
            .memory(|m| m.focused())
            .filter(|id| s.nodes.contains_key(id))
            .map_or(root, Id::accesskit_id);
        let mut nodes = vec![(root, node)];
        nodes.extend(
            std::mem::take(&mut s.nodes)
                .into_iter()
                .map(|(id, node)| (id.accesskit_id(), node)),
        );
        let mut tree = accesskit::Tree::new(root);
        tree.toolkit_name = Some("Worms 2 UI".to_owned());
        accesskit::TreeUpdate {
            nodes,
            tree: Some(tree),
            tree_id: accesskit::TreeId::ROOT,
            focus,
        }
    }
}
