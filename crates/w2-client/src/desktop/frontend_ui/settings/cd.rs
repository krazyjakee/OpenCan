//! CD208 order/check preferences. At Start the checked order becomes the
//! original game.dat playlist; the portable music-file rule below plays it.
use super::*;
use crate::frontend_cd::Editor;
use crate::profile_store::ContentStore;
// The modern menu's Music page.
pub(in crate::desktop) mod modern;
mod record;

const UNAVAILABLE: &str =
    "CD playback is unavailable. Checked tracks become the game music playlist.";
///Portable adaptation, not original behavior: CD audio track N plays this file.
pub(in crate::desktop) const DEFAULT_MUSIC_PATTERN: &str = "music/Track{NN}.ogg";
const MUSIC_FILES_BYTES: usize = 256;

///The visible modern rule mapping original CD track numbers to data files.
pub(in crate::desktop) struct MusicFiles {
    pattern: String,
    draft: String,
    store: Option<ContentStore>,
    message: String,
}

impl Default for MusicFiles {
    fn default() -> Self {
        Self {
            pattern: DEFAULT_MUSIC_PATTERN.to_owned(),
            draft: DEFAULT_MUSIC_PATTERN.to_owned(),
            store: None,
            message: String::new(),
        }
    }
}

impl MusicFiles {
    ///`{NN}` is the two-digit and `{N}` the plain CD track number. A FLAC
    ///file of the same name in the data folder plays instead (#109: Worms 2
    ///Plus ships its CD audio as lossless TrackNN.flac).
    pub(in crate::desktop) fn path(
        &self,
        track: u8,
        source: Option<&NativeDirectory>,
    ) -> Result<w2_assets::AssetPath, String> {
        let path = music_path(&self.pattern, track)?;
        Ok(source
            .and_then(|source| flac_beside(&path).filter(|flac| source.info(flac.as_str()).is_ok()))
            .unwrap_or(path))
    }
}

fn flac_beside(path: &w2_assets::AssetPath) -> Option<w2_assets::AssetPath> {
    let (stem, extension) = path.as_str().rsplit_once('.')?;
    if extension.eq_ignore_ascii_case("flac") {
        return None;
    }
    w2_assets::AssetPath::parse(&format!("{stem}.flac")).ok()
}

fn music_path(pattern: &str, track: u8) -> Result<w2_assets::AssetPath, String> {
    if !pattern.contains("{NN}") && !pattern.contains("{N}") {
        return Err("The music file pattern needs {NN} or {N} for the track number.".to_owned());
    }
    let path = pattern
        .replace("{NN}", &format!("{track:02}"))
        .replace("{N}", &track.to_string());
    let lower = path.to_ascii_lowercase();
    if ![".flac", ".ogg", ".wav"]
        .iter()
        .any(|extension| lower.ends_with(extension))
    {
        return Err("Music files must be .flac, .ogg or .wav.".to_owned());
    }
    w2_assets::AssetPath::parse(&path).map_err(|error| format!("Invalid music file path: {error}."))
}

///Not original: a battle never opens on the track the menu was just playing,
///so the menu music cannot seem to carry on into the game.
fn open_away_from(tracks: &mut [u8], menu: u8) {
    if tracks.len() > 1 && tracks[0] == menu {
        let last = tracks.len() - 1;
        tracks.swap(0, last);
    }
}

#[derive(Default)]
pub(in crate::desktop) struct CdSettings {
    titles: Vec<String>,
    saved: Option<[u32; 9]>,
    editor: Option<Editor>,
    store: Option<ContentStore>,
    message: String,
    last_row_click: Option<(usize, f64, ui::Pos2)>,
    pub(in crate::desktop) music: MusicFiles,
}

impl CdSettings {
    ///The applied order consumed by Start, before any unapplied editor change.
    pub(in crate::desktop) fn applied_order(&self) -> Option<[u32; 9]> {
        self.saved
    }
    pub(in crate::desktop) fn install_titles(&mut self, titles: Option<Vec<String>>) {
        self.titles = titles.unwrap_or_default();
        self.restore_saved();
    }
    fn restore_saved(&mut self) {
        self.last_row_click = None;
        self.editor = None;
        if self.titles.is_empty() {
            self.message = "Original CD titles are unavailable in this data import.".to_owned();
        } else if let Some(words) = self.saved {
            match Editor::new(words, self.titles.len()) {
                Ok(editor) => {
                    self.editor = Some(editor);
                    self.message = "Saved CD order loaded.".to_owned();
                }
                Err(error) => {
                    self.message = format!(
                        "CD order not loaded: {error}. Choose Default to replace it explicitly."
                    )
                }
            }
        } else if self.defaults().is_ok()
            && let Some(editor) = &mut self.editor
        {
            // Not original: with no saved order, battles still get music. The
            // Default order applies for this run; only a change is saved.
            self.saved = Some(editor.save_words());
            self.message = "Battles play every track until you choose your own.".to_owned();
        }
    }
    pub(super) fn status(&self) -> &str {
        &self.message
    }
    fn defaults(&mut self) -> Result<(), String> {
        if self.titles.is_empty() {
            return Err("Import original CD titles first.".to_owned());
        }
        let mut words = self.saved.unwrap_or([0; 9]);
        for (index, word) in words.iter_mut().enumerate().take(self.titles.len()) {
            *word = index as u32;
        }
        let mut editor = Editor::new(words, self.titles.len())?;
        editor.restore_defaults();
        self.editor = Some(editor);
        self.message = "Default CD order selected. Apply to retain it.".to_owned();
        Ok(())
    }
}

impl DesktopShell {
    pub(in crate::desktop) fn configure_original_cd_preferences(
        &mut self,
        directory: Result<Option<PathBuf>, String>,
    ) {
        let loaded = directory.and_then(|directory| {
            let Some(directory) = directory else {
                return Ok(None);
            };
            self.user_storage_allowed(&directory)?;
            let music = ContentStore::new(
                directory.clone(),
                vec![],
                "music-files-v1.txt",
                MUSIC_FILES_BYTES,
            )?;
            match music.load() {
                Ok(Some(bytes)) => match String::from_utf8(bytes)
                    .map_err(|_| "Saved music file pattern is not UTF-8.".to_owned())
                    .and_then(|pattern| music_path(&pattern, 2).map(|_| pattern))
                {
                    Ok(pattern) => {
                        self.menu_panel.settings.cd.music.draft = pattern.clone();
                        self.menu_panel.settings.cd.music.pattern = pattern;
                    }
                    Err(error) => {
                        self.menu_panel.settings.cd.music.message =
                            format!("{error} The default music files are used.")
                    }
                },
                Ok(None) => {}
                Err(error) => {
                    self.menu_panel.settings.cd.music.message =
                        format!("Music file setting not loaded: {error}. The default is used.")
                }
            }
            self.menu_panel.settings.cd.music.store = Some(music);
            let store = ContentStore::new(directory, vec![], "cd-order-v1.bin", record::MAX_BYTES)?;
            let saved = store
                .load()
                .and_then(|data| data.map(|data| record::decode(&data)).transpose());
            self.menu_panel.settings.cd.store = Some(store);
            saved
        });
        match loaded {
            Ok(saved) => {
                self.menu_panel.settings.cd.saved = saved;
                self.menu_panel.settings.cd.restore_saved();
            }
            Err(error) => {
                self.menu_panel.settings.cd.message =
                    format!("CD preferences not loaded: {error}. Previous file retained.")
            }
        }
    }

    fn apply_original_cd_preferences(&mut self) -> Result<(), String> {
        let state = &self.menu_panel.settings.cd;
        let mut staged = state
            .editor
            .clone()
            .ok_or("Choose Default or load a saved CD order first.")?;
        let words = staged.save_words();
        if let Some(store) = &state.store {
            self.user_storage_allowed(store.directory())?;
            store.save(&record::encode(words))?;
        }
        let state = &mut self.menu_panel.settings.cd;
        state.saved = Some(words);
        state.editor = Some(staged);
        state.message = if state.store.is_some() {
            "CD order saved."
        } else {
            "CD order applies for this run; user storage is unavailable."
        }
        .to_owned();
        Ok(())
    }

    fn shuffle_original_cd_preferences(&mut self) -> Result<(), String> {
        let previous = self.frontend_random_snapshot();
        let mut next = previous;
        let mut editor = self
            .menu_panel
            .settings
            .cd
            .editor
            .clone()
            .ok_or("Choose a CD order first.")?;
        editor.shuffle(&mut next)?;
        if !self.commit_frontend_random(previous, next) {
            return Err("Frontend random owner changed; previous CD order retained.".to_owned());
        }
        self.menu_panel.settings.cd.editor = Some(editor);
        Ok(())
    }

    /// Dialog208: the owner-draw track list 2092 and Select all/Deselect all.
    /// Play/Stop 2011/2015 are created hidden and are not shown.
    pub(super) fn original_cd_settings(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let layout =
            dialog_geometry::Layout::new(&self.menu_panel, 208, origin + ui::vec2(3.0, 25.0));
        layout.apply_font(ui);
        let list = layout.control(2092, [42, 28, 178, 148]);
        controls::bevel(
            ui.painter(),
            list.expand(1.0),
            true,
            Some(ui::Color32::WHITE),
        );
        //485f78/485fe2 are the208 CCheckListBox callbacks, not tree or
        //multiplayer list handlers. Pointer-down sounds even in its blank area.
        let mut list_sound = ui.is_enabled()
            && self.menu_panel.settings.cd.editor.is_some()
            && ui.input(|input| {
                input.pointer.button_pressed(ui::PointerButton::Primary)
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|point| list.contains(point))
            });
        let pointer_release =
            ui.input(|input| input.pointer.button_released(ui::PointerButton::Primary));
        let mut action = None;
        let list_help = self.menu_panel.original_string(2511).map(str::to_owned);
        layout.capture(ui, 2092, |ui| {
            controls::at(ui, list.shrink(2.0), "original-cd-settings", |ui| {
                let state = &mut self.menu_panel.settings.cd;
                if let Some(editor) = &mut state.editor {
                    ui::ScrollArea::vertical()
                        .id_salt("original-cd-rows")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for row in 0..editor.rows().len() {
                                let title_index = editor.rows()[row].title_index;
                                let mut checked = editor.rows()[row].checked;
                                ui.horizontal(|ui| {
                                    let response = ui.checkbox(&mut checked, "");
                                    response.widget_info(|| {
                                        ui::WidgetInfo::selected(
                                            ui::WidgetType::Checkbox,
                                            response.enabled(),
                                            checked,
                                            format!("Include {}", state.titles[title_index]),
                                        )
                                    });
                                    controls::resource_hint(ui, &response, list_help.as_deref());
                                    controls::focus(ui, &response);
                                    list_sound |= response.changed() && !pointer_release;
                                    if response.changed() {
                                        let _ = editor.set_checked(row, checked);
                                    }
                                    let response = ui.selectable_label(
                                        editor.selected() == Some(row),
                                        state.titles[title_index].as_str(),
                                    );
                                    response.widget_info(|| {
                                        ui::WidgetInfo::selected(
                                            ui::WidgetType::Button,
                                            response.enabled(),
                                            editor.selected() == Some(row),
                                            format!(
                                                "CD row {}: {}",
                                                row + 1,
                                                state.titles[title_index]
                                            ),
                                        )
                                    });
                                    controls::resource_hint(ui, &response, list_help.as_deref());
                                    controls::selection_focus(
                                        ui,
                                        &response,
                                        editor.selected() == Some(row),
                                    );
                                    list_sound |= response.clicked() && !pointer_release;
                                    if response.clicked() {
                                        let _ = editor.select(Some(row));
                                        if pointer_release
                                            && let Some(position) =
                                                ui.input(|input| input.pointer.interact_pos())
                                        {
                                            let now = ui.input(|input| input.time);
                                            // Portable native-host double-click policy:500ms and4
                                            //logical pixels on the same row. No timer/thread owner.
                                            let double = state.last_row_click.is_some_and(
                                                |(previous, time, point)| {
                                                    previous == row
                                                        && (0.0..=0.5).contains(&(now - time))
                                                        && point.distance(position) <= 4.0
                                                },
                                            );
                                            if double {
                                                let _ = editor
                                                    .set_checked(row, !editor.rows()[row].checked);
                                                state.last_row_click = None;
                                            } else {
                                                state.last_row_click = Some((row, now, position));
                                            }
                                        }
                                    }
                                });
                            }
                        });
                } else {
                    ui.label(UNAVAILABLE);
                }
            })
        });
        if list_sound {
            self.request_frontend_waveform(24);
        }
        let available = self.menu_panel.settings.cd.editor.is_some();
        for (id, fallback, units, code) in [
            (2020, "Select all", [235, 32, 129, 14], 2),
            (2021, "Deselect all", [236, 52, 129, 14], 3),
        ] {
            let label = self
                .menu_panel
                .original_string(id)
                .unwrap_or(fallback)
                .to_owned();
            let response = controls::button(
                ui,
                layout.control(u32::from(id), units),
                ("original-cd-select", id),
                &label,
                available,
                false,
            );
            layout.track(u32::from(id), &response);
            controls::control_hint(ui, &response, &self.menu_panel, id);
            if response.clicked() {
                action = Some(code);
            }
        }
        self.run_cd_action(action);
        layout.finish(ui);
    }

    ///Every original Start runs42bb04 then42bd87 on the applied CD order,
    ///consuming the frontend random owner even when no file can play.438720
    ///installs a nonzero playlist and plays its first track. The portable
    ///music-file rule maps each CD track word; nothing here touches gameplay.
    pub(in crate::desktop) fn original_match_music(
        &mut self,
        session: w2_app::SessionId,
    ) -> Result<Option<crate::cue_audio::music::SourceMusicPlaylist>, String> {
        let Some(words) = self.menu_panel.settings.cd.applied_order() else {
            return Ok(None);
        };
        let previous = self.frontend_random_snapshot();
        let mut next = previous;
        let mut tracks = crate::frontend_cd::game_playlist(&words, &mut next);
        if !self.commit_frontend_random(previous, next) {
            return Err("the frontend random owner changed during Start.".to_owned());
        }
        open_away_from(&mut tracks, crate::desktop::menu::MENU_TRACK);
        if tracks.is_empty() {
            return Ok(None);
        }
        let source = self
            .source
            .clone()
            .ok_or("no data folder is selected for music files.")?;
        let mut assets: Vec<(u32, w2_assets::AssetPath)> = Vec::new();
        for track in &tracks {
            let word = u32::from(*track);
            if !assets.iter().any(|(prior, _)| *prior == word) {
                assets.push((
                    word,
                    self.menu_panel
                        .settings
                        .cd
                        .music
                        .path(*track, Some(source.as_ref()))?,
                ));
            }
        }
        let words = tracks.iter().copied().map(u32::from).collect::<Vec<_>>();
        //42a950 opened the device (+4=1); playback availability is reported later.
        crate::cue_audio::music::SourceMusicPlaylist::new(session, source, 1, &words, 0, assets)
            .map(Some)
    }

    ///Results47e700 uses the same checked portable file rule as game music.
    ///The source/session owner checks still run before playback replaces Music.
    pub(in crate::desktop) fn original_results_music(
        &self,
        session: w2_app::SessionId,
        track: u8,
        repeat: bool,
    ) -> Result<Option<crate::cue_audio::music::SourceMusicPlaylist>, String> {
        let Some(source) = self.source.clone() else {
            return Ok(None);
        };
        let path = self
            .menu_panel
            .settings
            .cd
            .music
            .path(track, Some(source.as_ref()))?;
        crate::cue_audio::music::SourceMusicPlaylist::results(session, source, track, repeat, path)
            .map(Some)
    }

    fn apply_music_files(&mut self, pattern: String) -> Result<(), String> {
        music_path(&pattern, 2)?;
        let music = &self.menu_panel.settings.cd.music;
        if let Some(store) = &music.store {
            self.user_storage_allowed(store.directory())?;
            store.save(pattern.as_bytes())?;
        }
        let music = &mut self.menu_panel.settings.cd.music;
        music.message = if music.store.is_some() {
            "Music files saved."
        } else {
            "Music files apply for this run; user storage is unavailable."
        }
        .to_owned();
        music.draft = pattern.clone();
        music.pattern = pattern;
        Ok(())
    }

    ///A portable adaptation: the original game played CD audio tracks.
    fn music_files_extension(&mut self, ui: &mut ui::Ui) {
        ui.separator();
        ui.label("Game music files (additional setting, not part of the original game)");
        ui.label(
            "The original game plays CD audio track N. This port plays the file below from the selected data folder instead; {NN} is the two-digit track number. A .flac file of the same name plays instead when present. A missing file stays silent.",
        );
        let response = ui.add(
            ui::TextEdit::singleline(&mut self.menu_panel.settings.cd.music.draft)
                .char_limit(MUSIC_FILES_BYTES),
        );
        response.widget_info(|| {
            ui::WidgetInfo::text_edit(
                response.enabled(),
                "",
                &self.menu_panel.settings.cd.music.draft,
                "Game music file pattern",
            )
        });
        controls::focus(ui, &response);
        let mut apply = None;
        ui.horizontal_wrapped(|ui| {
            for (label, pattern) in [
                ("Apply music files", None),
                ("Default music files", Some(DEFAULT_MUSIC_PATTERN)),
            ] {
                let response = ui.button(label);
                controls::focus(ui, &response);
                if response.clicked() {
                    apply = Some(pattern.map_or_else(
                        || self.menu_panel.settings.cd.music.draft.clone(),
                        str::to_owned,
                    ));
                }
            }
        });
        if let Some(pattern) = apply
            && let Err(error) = self.apply_music_files(pattern)
        {
            self.menu_panel.settings.cd.music.message =
                format!("{error} The previous music files are retained.");
        }
        let message = &self.menu_panel.settings.cd.music.message;
        if !message.is_empty() {
            ui.label(message.as_str());
        }
    }

    /// Modern order transactions for the same CD208 editor; not original controls.
    pub(super) fn music_order_extension(&mut self, ui: &mut ui::Ui) {
        ui.label(UNAVAILABLE);
        let state = &self.menu_panel.settings.cd;
        let available = state.editor.is_some();
        let defaults = !state.titles.is_empty();
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            for (label, code, enabled) in [
                ("Move up", 0, available),
                ("Move down", 1, available),
                ("Shuffle CD", 4, available),
                ("Default CD", 5, defaults),
                ("Apply CD order", 6, available),
                ("Cancel CD changes", 7, available),
            ] {
                let response = ui.add_enabled(enabled, ui::Button::new(label));
                controls::focus(ui, &response);
                if response.clicked() {
                    action = Some(code);
                }
            }
        });
        self.run_cd_action(action);
        self.music_files_extension(ui);
    }

    fn run_cd_action(&mut self, action: Option<u8>) {
        let Some(code) = action else {
            return;
        };
        let result = match code {
            0..=3 => match self.menu_panel.settings.cd.editor.as_mut() {
                Some(editor) => match code {
                    0 => editor.move_selected_up().map(|_| ()),
                    1 => editor.move_selected_down().map(|_| ()),
                    2 => {
                        editor.check_all();
                        Ok(())
                    }
                    _ => {
                        editor.check_none();
                        Ok(())
                    }
                },
                None => Err("Choose Default or load a saved CD order first.".to_owned()),
            },
            4 => self.shuffle_original_cd_preferences(),
            5 => self.menu_panel.settings.cd.defaults(),
            6 => self.apply_original_cd_preferences(),
            _ => {
                self.menu_panel.settings.cd.restore_saved();
                Ok(())
            }
        };
        if let Err(error) = result {
            self.menu_panel.settings.cd.message = error;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_install_plays_every_title_in_disc_order() {
        let mut cd = CdSettings::default();
        cd.install_titles(Some((0..7).map(|title| format!("Title {title}")).collect()));
        let words = cd.applied_order().expect("a default battle order");
        for (index, word) in words[..7].iter().enumerate() {
            assert_eq!(*word, index as u32 | 0x8000_0000);
        }
        assert_eq!(words[7..], [0, 0]);
    }

    #[test]
    fn a_saved_order_is_kept_and_missing_titles_give_no_default() {
        let mut cd = CdSettings::default();
        let saved = [0x8000_0002, 1, 0x8000_0000, 0, 0, 0, 0, 0, 0];
        cd.saved = Some(saved);
        cd.install_titles(Some(vec!["A".into(), "B".into(), "C".into()]));
        assert_eq!(cd.applied_order(), Some(saved));
        let mut cd = CdSettings::default();
        cd.install_titles(None);
        assert_eq!(cd.applied_order(), None);
    }

    #[test]
    fn a_battle_does_not_open_on_the_menu_track() {
        let mut tracks = [3, 5, 9, 4];
        open_away_from(&mut tracks, 3);
        assert_eq!(tracks, [4, 5, 9, 3]);
        let mut tracks = [5, 3];
        open_away_from(&mut tracks, 3);
        assert_eq!(tracks, [5, 3]);
        let mut only = [3];
        open_away_from(&mut only, 3);
        assert_eq!(only, [3]);
    }

    #[test]
    fn a_flac_track_plays_before_the_named_ogg() {
        let root = std::env::temp_dir().join(format!("w2-flac-music-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Music")).unwrap();
        for name in ["Track03.FLAC", "Track03.ogg", "Track04.ogg"] {
            std::fs::write(root.join("Music").join(name), b"x").unwrap();
        }
        let source = NativeDirectory::open(&root).unwrap();
        let music = MusicFiles::default();
        let path = |track, source| music.path(track, source).unwrap().as_str().to_owned();
        assert_eq!(
            path(3, Some(&source)).to_ascii_lowercase(),
            "music/track03.flac"
        );
        assert_eq!(path(4, Some(&source)), "music/Track04.ogg");
        assert_eq!(path(3, None), "music/Track03.ogg");
        assert!(music_path("music/Track{NN}.flac", 3).is_ok());
        assert!(music_path("music/Track{NN}.mp3", 3).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
