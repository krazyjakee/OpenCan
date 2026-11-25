//! Native open-file, folder-picker and error dialogs. File/folder dialogs run
//! off the event-loop thread where the platform allows, so the window keeps
//! painting while a dialog is open.
use crate::{FileDialogResult, FilePickRequest, FolderPickRequest};
use std::{path::PathBuf, sync::mpsc};
use winit::window::Window;

/// Show a native modal error dialog with an OK button.
pub fn show_error_dialog(title: &str, message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(message)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

#[derive(Default)]
pub(super) struct FileDialog {
    pending: Option<mpsc::Receiver<Option<PathBuf>>>,
}

impl FileDialog {
    pub(super) fn open(&mut self, window: &Window, request: FilePickRequest) {
        if self.pending.is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title(request.title)
            .add_filter(request.filter_name, &request.extensions)
            .set_parent(window);
        if let Some(directory) = request.directory {
            dialog = dialog.set_directory(directory);
        }
        let (sender, receiver) = mpsc::channel();
        // AppKit dialogs must run on the main thread; the others are modal to
        // the parent window without blocking this event loop.
        #[cfg(target_os = "macos")]
        let _ = sender.send(dialog.pick_file());
        #[cfg(not(target_os = "macos"))]
        std::thread::spawn(move || {
            let _ = sender.send(dialog.pick_file());
        });
        self.pending = Some(receiver);
    }

    pub(super) fn open_folder(&mut self, window: &Window, request: FolderPickRequest) {
        if self.pending.is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title(request.title)
            .set_parent(window);
        if let Some(directory) = request.directory {
            dialog = dialog.set_directory(directory);
        }
        let (sender, receiver) = mpsc::channel();
        // AppKit dialogs must run on the main thread; the others are modal to
        // the parent window without blocking this event loop.
        #[cfg(target_os = "macos")]
        let _ = sender.send(dialog.pick_folder());
        #[cfg(not(target_os = "macos"))]
        std::thread::spawn(move || {
            let _ = sender.send(dialog.pick_folder());
        });
        self.pending = Some(receiver);
    }

    pub(super) fn poll(&mut self) -> Option<FileDialogResult> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(path) => path.map_or(FileDialogResult::Cancelled, FileDialogResult::Chosen),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => FileDialogResult::Cancelled,
        };
        self.pending = None;
        Some(result)
    }
}
