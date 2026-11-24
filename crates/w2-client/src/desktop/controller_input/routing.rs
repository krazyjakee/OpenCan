//! Input ownership decisions shared by the native controller adapter and tests.
use w2_platform::controller::{MenuAction, MenuController};
use w2_ui as ui;

pub(super) enum ControllerInput {
    Menu(MenuAction),
    CancelCapture,
}

pub(in crate::desktop) fn window_available(input: &ui::RawInput) -> bool {
    input.focused
        && !input
            .events
            .iter()
            .any(|event| matches!(event, ui::Event::WindowFocused(false)))
        && !input
            .viewports
            .get(&input.viewport_id)
            .is_some_and(|viewport| {
                viewport.focused == Some(false)
                    || viewport.minimized == Some(true)
                    || viewport.occluded == Some(true)
            })
}

pub(super) fn next_input(
    router: &mut MenuController,
    capturing: bool,
    focused: bool,
) -> Option<ControllerInput> {
    if capturing {
        // The entire queued batch belongs to capture. Keep button/axis
        // history, but never replay remaining actions after cancellation
        // or a physical key completes capture later in this frame.
        let mut cancel = false;
        while let Some(action) = router.next_action(focused) {
            cancel |= action == MenuAction::Back;
        }
        cancel.then_some(ControllerInput::CancelCapture)
    } else {
        router.next_action(focused).map(ControllerInput::Menu)
    }
}
