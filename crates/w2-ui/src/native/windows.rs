//! Apply UIA trees on the window thread; raise notifications between winit pumps.
//! UIA may synchronously send WM_GETOBJECT and pump messages. Doing that inside
//! RedrawRequested can re-enter winit while its application handler is borrowed.
use super::{Host, Result};
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_windows::{HWND, QueuedEvents, SubclassingAdapter};
use winit::{
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    platform::pump_events::{EventLoopExtPumpEvents, PumpStatus},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowId},
};

struct Requests {
    window: WindowId,
    proxy: EventLoopProxy<accesskit_winit::Event>,
}
impl Requests {
    fn send(&self, event: accesskit_winit::WindowEvent) {
        let _ = self.proxy.send_event(accesskit_winit::Event {
            window_id: self.window,
            window_event: event,
        });
    }
}
impl ActivationHandler for Requests {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.send(accesskit_winit::WindowEvent::InitialTreeRequested);
        None
    }
}
impl ActionHandler for Requests {
    fn do_action(&mut self, request: ActionRequest) {
        self.send(accesskit_winit::WindowEvent::ActionRequested(request));
    }
}

#[derive(Default)]
struct Notifications<T>(Vec<T>);
impl<T> Notifications<T> {
    fn push(&mut self, events: T) {
        self.0.push(events);
    }
    fn raise(&mut self, mut notify: impl FnMut(T)) {
        for events in std::mem::take(&mut self.0) {
            notify(events);
        }
    }
}

pub(super) struct Adapter {
    inner: SubclassingAdapter,
    notifications: Notifications<QueuedEvents>,
}
impl Adapter {
    pub(super) fn with_event_loop_proxy(
        _: &ActiveEventLoop,
        window: &Window,
        proxy: EventLoopProxy<accesskit_winit::Event>,
    ) -> Self {
        let RawWindowHandle::Win32(handle) = window
            .window_handle()
            .expect("the Windows window has a native handle")
            .as_raw()
        else {
            unreachable!("the Windows desktop window uses a Win32 handle")
        };
        let requests = || Requests {
            window: window.id(),
            proxy: proxy.clone(),
        };
        Self {
            inner: SubclassingAdapter::new(
                HWND(handle.hwnd.get() as *mut _),
                requests(),
                requests(),
            ),
            notifications: Notifications(Vec::new()),
        }
    }
    pub(super) fn process_event(&mut self, _: &Window, _: &WindowEvent) {
        // SubclassingAdapter owns native focus and WM_GETOBJECT handling.
    }
    pub(super) fn update_if_active(&mut self, update: impl FnOnce() -> TreeUpdate) {
        if let Some(events) = self.inner.update_if_active(update) {
            self.notifications.push(events);
        }
    }
    fn raise_pending(&mut self) {
        self.notifications.raise(QueuedEvents::raise);
    }
}

pub(super) fn run(mut event_loop: EventLoop<accesskit_winit::Event>, host: &mut Host) -> Result {
    loop {
        // Rendering and lifecycle handling stay inside winit callbacks. Only
        // UIA notifications are deferred until its handler borrow has ended.
        let status = event_loop.pump_app_events(None, host);
        if let Some(adapter) = &mut host.adapter {
            adapter.raise_pending();
        }
        if let PumpStatus::Exit(code) = status {
            return if code == 0 {
                Ok(())
            } else {
                Err(winit::error::EventLoopError::ExitFailure(code).into())
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Notifications;
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn tree_notifications_wait_for_callback_return_and_keep_their_order() {
        let in_callback = Rc::new(Cell::new(true));
        let mut notifications = Notifications(Vec::new());
        let mut observed = Vec::new();
        notifications.push("tree changed");
        notifications.push("focus changed");
        assert!(observed.is_empty());
        in_callback.set(false);
        notifications.raise(|event| {
            assert!(!in_callback.get(), "UIA must not pump inside the callback");
            observed.push(event);
        });
        assert_eq!(observed, ["tree changed", "focus changed"]);
        notifications.raise(|_| panic!("notifications must be delivered once"));
    }
}
