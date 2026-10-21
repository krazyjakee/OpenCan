//! The normal Setup consumer of bounded background profile jobs.
use super::*;
use crate::profile_store::{ProfileStore, UserProfile};
use sha2::{Digest, Sha256};

impl DesktopShell {
    pub(super) fn job_owner_stamp(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        // These are retained UI selections, not RNG state or original identities.
        for value in [
            format!("{:?}", self.shell.view()),
            format!("{:?}", self.shell.app().draft()),
            self.shell.notes().to_owned(),
            self.shell.seed_text().to_owned(),
            self.root_text.clone(),
            self.preview_file.clone(),
            self.archive_entry.clone(),
            self.landscape_slot.to_string(),
            self.scene_landscape_path.clone(),
            self.scene_sprite_archive_path.clone(),
            self.scene_sprite_entry.clone(),
            format!("{:?}", self.scene_anchor),
            self.bank_file.clone(),
            self.setup_file.clone(),
            self.teams_path.clone(),
            self.options_path.clone(),
            self.weapon_path.clone(),
            self.bank_directory.clone(),
            self.text_scale.to_bits().to_string(),
            format!("{:?}", self.hotseat_options),
        ] {
            hash.update((value.len() as u64).to_le_bytes());
            hash.update(value.as_bytes());
        }
        hash.finalize().into()
    }

    fn profile_store(&self) -> Result<ProfileStore, String> {
        let directory = self
            .walk_preferences
            .as_ref()
            .ok_or("User storage is unavailable. Setup is retained for this run.")?
            .directory();
        self.user_storage_allowed(directory)?;
        ProfileStore::new(directory.to_owned())
    }

    pub(super) fn save_setup_profile(&mut self) {
        let result = self.profile_store().and_then(|store| {
            let root = self
                .selected_root
                .as_ref()
                .ok_or("Choose a data folder before saving a setup profile.")?;
            let content_bytes = self
                .shell
                .imported_teams()
                .map_or(0, |value| value.raw_bytes().len())
                + self
                    .shell
                    .imported_options()
                    .map_or(0, |value| value.raw_bytes().len())
                + self
                    .shell
                    .imported_weapons()
                    .map_or(0, |value| value.raw_bytes().len())
                + self
                    .setup_import
                    .as_ref()
                    .map_or(0, |value| value.raw_bytes().len());
            if content_bytes > crate::profile_store::MAX_PROFILE_BYTES {
                return Err("Applied content exceeds the one-MiB profile limit.".to_owned());
            }
            let choices = self.hotseat_options;
            let profile = UserProfile {
                data_root: root
                    .to_str()
                    .ok_or("Data folder is not a supported UTF-8 path.")?
                    .to_owned(),
                paths: [
                    self.preview_file.clone(),
                    self.scene_landscape_path.clone(),
                    self.scene_sprite_archive_path.clone(),
                    self.scene_sprite_entry.clone(),
                    self.bank_file.clone(),
                    self.bank_directory.clone(),
                    self.setup_file.clone(),
                    self.teams_path.clone(),
                    self.options_path.clone(),
                    self.weapon_path.clone(),
                ],
                seed: self
                    .shell
                    .app()
                    .draft()
                    .seed
                    .map_or_else(String::new, |seed| seed.to_string()),
                notes: self.shell.notes().to_owned(),
                preview_entry: self.archive_entry.clone(),
                landscape_slot: self.landscape_slot as u8,
                text_percent: (self.text_scale * 100.0).round() as u16,
                choices: [
                    choices.worms_per_team[0],
                    choices.worms_per_team[1],
                    choices.worms_per_team[2],
                    choices.worms_per_team[3],
                    choices.worms_per_team[4],
                    choices.worms_per_team[5],
                    choices.first_team,
                    choices.gravity_percent,
                    choices.fuse_seconds,
                ],
                selectors: self.shell.team_selectors(),
                teams: self
                    .shell
                    .imported_teams()
                    .map(|value| value.raw_bytes().to_vec()),
                options: self
                    .shell
                    .imported_options()
                    .map(|value| value.raw_bytes().to_vec()),
                weapons: self
                    .shell
                    .imported_weapons()
                    .map(|value| value.raw_bytes().to_vec()),
                setup: self
                    .setup_import
                    .as_ref()
                    .map(|value| value.raw_bytes().to_vec()),
            };
            self.worker.save_profile(store, profile)
        });
        match result {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = "Saving applied setup profile…".to_owned();
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn restore_setup_profile(&mut self) {
        match self
            .profile_store()
            .and_then(|store| self.worker.restore_profile(store))
        {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = "Restoring saved setup profile…".to_owned();
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn accept_setup_profile(
        &mut self,
        ctx: &ui::Context,
        profile: Box<UserProfile>,
        shell: Box<Shell>,
        source: Arc<NativeDirectory>,
        migrated: bool,
    ) {
        if self.shell.view() != View::Setup {
            self.data_message =
                "Profile finished outside Setup. Previous setup retained.".to_owned();
            return;
        }
        let setup_import = match profile
            .setup
            .as_deref()
            .map(SetupImport::from_bytes)
            .transpose()
        {
            Ok(value) => value.map(Box::new),
            Err(error) => {
                self.data_message = error.to_string();
                return;
            }
        };
        let root = profile.root();
        let match_options = profile.match_options();
        let directory = match self.profile_store() {
            Ok(store) => store.directory().to_owned(),
            Err(error) => {
                self.data_message = error;
                return;
            }
        };
        if canonical_user_location(&directory)
            .ok()
            .zip(std::fs::canonicalize(&root).ok())
            .is_none_or(|(directory, root)| directory.starts_with(root))
        {
            self.data_message =
                "Profile storage must be outside original game data. Previous setup retained."
                    .to_owned();
            return;
        }
        if self.selected_root.as_ref() != Some(&root) {
            let files = source.files().count();
            self.accept_worker_poll(
                ctx,
                WorkerPoll::Finished(Ok(Inspection::Directory {
                    source: Arc::clone(&source),
                    root: root.clone(),
                    files,
                    health: None,
                })),
            );
        }
        self.source = Some(source);
        self.shell = *shell;
        self.setup_import = setup_import;
        self.setup_summary = if self.setup_import.is_some() {
            "Saved applied GAME setup restored.".to_owned()
        } else {
            String::new()
        };
        self.team_choices = profile.selectors;
        [
            self.preview_file,
            self.scene_landscape_path,
            self.scene_sprite_archive_path,
            self.scene_sprite_entry,
            self.bank_file,
            self.bank_directory,
            self.setup_file,
            self.teams_path,
            self.options_path,
            self.weapon_path,
        ] = profile.paths;
        self.archive_entry = profile.preview_entry;
        self.landscape_slot = usize::from(profile.landscape_slot);
        self.text_scale = f32::from(profile.text_percent) / 100.0;
        self.hotseat_options = match_options;
        self.weapon_editor = None;
        self.options_summary = "Saved option scheme restored.".to_owned();
        self.teams_summary = "Saved team pool and selection restored.".to_owned();
        self.weapon_summary = "Saved applied weapon scheme restored.".to_owned();
        self.data_message = if migrated {
            "Older setup migrated in memory. Save to commit the current format."
        } else {
            "Saved setup profile restored. Original files remain unchanged."
        }
        .to_owned();
    }

    pub(super) fn profile_storage_ui(&mut self, ui: &mut ui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.worker.busy(), ui::Button::new("Save setup profile"))
                .clicked()
            {
                self.save_setup_profile();
            }
            if ui
                .add_enabled(!self.worker.busy(), ui::Button::new("Restore saved setup"))
                .clicked()
            {
                self.restore_setup_profile();
            }
            if ui
                .add_enabled(
                    !self.worker.busy(),
                    ui::Button::new("Clear decoded preview cache"),
                )
                .clicked()
            {
                self.worker.clear_preview_cache();
            }
        });
        if !self.worker.busy() {
            let (count, bytes) = self.worker.preview_cache_usage();
            ui.small(format!("Decoded preview cache: {count} resources, {bytes} bytes. Saved profiles contain applied content and selections."));
        }
    }
}
