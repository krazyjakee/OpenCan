use super::super::*;
use super::store::VideoDetailStore;

impl DesktopShell {
    pub(in crate::desktop) fn configure_original_video_preferences(
        &mut self,
        store: Result<Option<VideoDetailStore>, String>,
    ) {
        let loaded = store.and_then(|store| {
            self.video_preferences = store;
            let Some(store) = &self.video_preferences else {
                return Ok(None);
            };
            self.user_storage_allowed(store.directory())?;
            store.load()
        });
        match loaded {
            Ok(Some(detail)) => {
                // The same validated value supplies the menu and the normal/replay view.
                self.restore_original_video_detail(detail)
                    .expect("checked stored detail");
                self.video_detail =
                    crate::scene_detail::Selection::new(1, detail).expect("checked stored detail");
                self.menu_panel.settings.video.message = "Saved video detail loaded.".to_owned();
            }
            Ok(None) => {}
            Err(error) => {
                self.menu_panel.settings.video.message =
                    format!("Video detail not loaded: {error}. Current choice retained.")
            }
        }
    }

    pub(in crate::desktop) fn apply_original_video_detail(
        &mut self,
        detail: u8,
    ) -> Result<(), String> {
        // Validate the complete new choice before either storage or UI state changes.
        let choice = self.video_detail.changed(detail)?;
        if let Some(store) = &self.video_preferences {
            self.user_storage_allowed(store.directory())?;
            store.save(detail)?;
        }
        self.video_detail = choice;
        Ok(())
    }
}
