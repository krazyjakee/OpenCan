use super::*;

/// Apply the adapter's incremental update to a full current test observation.
/// Detached subtrees are removed through the current root/children graph.
pub(in crate::desktop) fn retain_accesskit_tree(
    previous: &mut Option<ui::accesskit::TreeUpdate>,
    update: &ui::accesskit::TreeUpdate,
) {
    use std::collections::{BTreeMap, BTreeSet};
    // AccessKit's Windows adapter panics on a child listed by two parents.
    let mut children = BTreeSet::new();
    for (parent, node) in &update.nodes {
        for child in node.children() {
            assert!(
                children.insert(*child),
                "{child:?} has a second parent {parent:?}"
            );
        }
    }
    let mut nodes = BTreeMap::new();
    let mut tree = None;
    if let Some(previous) = previous.take() {
        assert_eq!(
            previous.tree_id, update.tree_id,
            "The harness observes one AccessKit tree"
        );
        nodes.extend(previous.nodes);
        tree = previous.tree;
    }
    nodes.extend(update.nodes.iter().cloned());
    let tree = update
        .tree
        .clone()
        .or(tree)
        .expect("Initial AccessKit tree metadata");
    let mut reachable = BTreeSet::new();
    let mut pending = vec![tree.root];
    while let Some(id) = pending.pop() {
        if !reachable.insert(id) {
            continue;
        }
        let node = nodes.get(&id).expect("Reachable AccessKit node is present");
        pending.extend(node.children().iter().copied());
    }
    *previous = Some(ui::accesskit::TreeUpdate {
        nodes: nodes
            .into_iter()
            .filter(|(id, _)| reachable.contains(id))
            .collect(),
        tree: Some(tree),
        tree_id: update.tree_id,
        focus: update.focus,
    });
}

/// Headless frames of the actual desktop root through the raw input hook,
/// retaining the AccessKit tree and the focused widget's FocusGained info.
pub(in crate::desktop) struct Harness {
    pub(in crate::desktop) ctx: ui::Context,
    time: f64,
    focus: Option<ui::Id>,
    info: Option<ui::WidgetInfo>,
    pub(in crate::desktop) tree: Option<ui::accesskit::TreeUpdate>,
    /// Screen size in UI points.
    pub(in crate::desktop) viewport: ui::Vec2,
    /// Native scale reported for the root viewport; `None` leaves it unset.
    pub(in crate::desktop) native_pixels_per_point: Option<f32>,
    /// Native file dialog outcome delivered with the next frame.
    pub(in crate::desktop) file_dialog: Option<ui::FileDialogResult>,
}

impl Harness {
    pub(in crate::desktop) fn new() -> Self {
        let ctx = ui::Context::default();
        ctx.enable_accesskit();
        ctx.options_mut(|options| options.max_passes = std::num::NonZeroUsize::new(1).unwrap());
        Self {
            ctx,
            time: 0.0,
            focus: None,
            info: None,
            tree: None,
            viewport: ui::vec2(800.0, 600.0),
            native_pixels_per_point: None,
            file_dialog: None,
        }
    }

    /// A `window` of physical pixels shown at UI `zoom`.
    pub(in crate::desktop) fn zoomed(window: (f32, f32), zoom: f32) -> Self {
        let mut harness = Self::new();
        harness.ctx.set_zoom_factor(zoom);
        harness.viewport = ui::vec2(window.0, window.1) / zoom;
        harness
    }

    pub(in crate::desktop) fn frame(
        &mut self,
        desktop: &mut DesktopShell,
        events: Vec<ui::Event>,
    ) -> ui::FullOutput {
        self.frame_with(desktop, events, DesktopShell::show_root_ui)
    }

    /// One frame that draws `draw` instead of the whole desktop root.
    pub(in crate::desktop) fn frame_with(
        &mut self,
        desktop: &mut DesktopShell,
        events: Vec<ui::Event>,
        mut draw: impl FnMut(&mut DesktopShell, &mut ui::Ui),
    ) -> ui::FullOutput {
        self.time += 1.0 / 60.0;
        let mut input = ui::RawInput {
            screen_rect: Some(ui::Rect::from_min_size(ui::Pos2::ZERO, self.viewport)),
            time: Some(self.time),
            focused: true,
            events,
            file_dialog: self.file_dialog.take(),
            ..Default::default()
        };
        if self.native_pixels_per_point.is_some() {
            input
                .viewports
                .get_mut(&ui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = self.native_pixels_per_point;
        }
        w2_ui::native::App::raw_input_hook(desktop, &self.ctx, &mut input);
        let mut output = self.ctx.run_ui(input, |ui| draw(desktop, ui));
        if let Some(update) = &output.platform_output.accesskit_update {
            self.retain_accesskit_update(update);
        }
        let focus = self.ctx.memory(|memory| memory.focused());
        if focus != self.focus {
            self.info = None;
        }
        self.focus = focus;
        for event in &output.platform_output.events {
            if let ui::output::OutputEvent::FocusGained(info) = event {
                self.info = Some(info.clone());
            }
        }
        // This headless harness has no renderer. Acknowledge texture updates
        // here while retaining the platform, focus and semantic output.
        output.textures_delta.clear();
        output
    }

    fn retain_accesskit_update(&mut self, update: &ui::accesskit::TreeUpdate) {
        retain_accesskit_tree(&mut self.tree, update);
    }
}

/// A press and release of `key` while `modifiers` are held.
pub(in crate::desktop) fn key_events(key: ui::Key, modifiers: ui::Modifiers) -> Vec<ui::Event> {
    let mut events = vec![ui::Event::ModifiersChanged(modifiers)];
    events.extend([true, false].map(|pressed| ui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }));
    events
}
