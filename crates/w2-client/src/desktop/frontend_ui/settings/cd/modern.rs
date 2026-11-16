//! The modern menu's Music page: the same CD208 order editor, applied and
//! saved after every change instead of waiting for "Apply CD order".
use super::*;

/// One row of the battle playlist.
pub(in crate::desktop) struct MusicRow {
    pub title: String,
    /// The CD track this row plays (title index + 3, as Start copies it).
    pub track: u8,
    pub checked: bool,
}

/// A change made on the Music page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum MusicEdit {
    Toggle(usize),
    Up(usize),
    Down(usize),
    Shuffle,
    /// The explicit Default action: every title, in disc order.
    Default,
}

impl DesktopShell {
    /// The playlist rows, or `None` when no order has been chosen yet.
    pub(in crate::desktop) fn menu_music_rows(&self) -> Option<Vec<MusicRow>> {
        let state = &self.menu_panel.settings.cd;
        let editor = state.editor.as_ref()?;
        Some(
            editor
                .rows()
                .iter()
                .map(|row| MusicRow {
                    title: state.titles[row.title_index].clone(),
                    track: u8::try_from(row.title_index + 3).unwrap_or(u8::MAX),
                    checked: row.checked,
                })
                .collect(),
        )
    }

    /// Whether the data import supplied the original CD titles.
    pub(in crate::desktop) fn menu_music_titles(&self) -> bool {
        !self.menu_panel.settings.cd.titles.is_empty()
    }

    pub(in crate::desktop) fn menu_music_status(&self) -> &str {
        self.menu_panel.settings.cd.status()
    }

    /// The music file that stands in for CD `track`.
    pub(in crate::desktop) fn menu_music_file(
        &self,
        track: u8,
    ) -> Result<w2_assets::AssetPath, String> {
        self.menu_panel
            .settings
            .cd
            .music
            .path(track, self.source.as_deref())
    }

    /// Make one change and save the order. A failed save keeps the edit on
    /// screen with the reason; the saved order is unchanged.
    pub(in crate::desktop) fn menu_music_edit(&mut self, edit: MusicEdit) -> Result<(), String> {
        match edit {
            MusicEdit::Default => self.menu_panel.settings.cd.defaults()?,
            MusicEdit::Shuffle => self.shuffle_original_cd_preferences()?,
            MusicEdit::Toggle(row) | MusicEdit::Up(row) | MusicEdit::Down(row) => {
                let editor = self
                    .menu_panel
                    .settings
                    .cd
                    .editor
                    .as_mut()
                    .ok_or("Choose the music for battles first.")?;
                match edit {
                    MusicEdit::Toggle(row) => {
                        let checked = editor
                            .rows()
                            .get(row)
                            .ok_or("That track is not in the list.")?
                            .checked;
                        editor.set_checked(row, !checked)?;
                    }
                    MusicEdit::Up(_) => {
                        editor.select(Some(row))?;
                        editor.move_selected_up()?;
                    }
                    _ => {
                        editor.select(Some(row))?;
                        editor.move_selected_down()?;
                    }
                }
            }
        }
        self.apply_original_cd_preferences()
            .inspect_err(|error| self.menu_panel.settings.cd.message = error.clone())
    }
}
