use super::*;
use crate::StringErr;
use crate::profile_store::ContentStore;
use crate::terrain_editor::{FILE_NAME, MAX_SAVED_BYTES};

impl DesktopShell {
    pub(super) fn terrain_content_store(
        &self,
        name: &str,
        limit: usize,
        header: ([u8; 8], u32),
    ) -> Result<ContentStore, String> {
        let (directory, roots) = self.editor_storage(
            "User storage is unavailable. Terrain can still be used for this run.",
        )?;
        let (magic, newest) = header;
        ContentStore::new(directory, roots, name, limit)
            .map(|store| store.with_version_guard(magic, newest))
    }
    pub(super) fn load_saved_terrain(&mut self) {
        if self.worker.busy() {
            self.terrain_panel.message =
                "Wait for the current terrain operation or cancel it first.".to_owned();
            return;
        }
        let attempt = (|| {
            let store = self.terrain_content_store(
                FILE_NAME,
                MAX_SAVED_BYTES,
                crate::terrain_editor::SAVED_TERRAIN_HEADER,
            )?;
            let ticket = self.terrain_panel.editor.begin_generation()?;
            let prepared = Arc::new(std::sync::Mutex::new(None));
            let output = Arc::clone(&prepared);
            // The existing domain callback validates and prepares this bounded
            // result on the same worker. Its request owns the single-use cell;
            // cancelled/stale requests drop it without touching the editor.
            self.worker.load_content(store, move |bytes| {
                let snapshot = TerrainSave::decode(bytes)?;
                let preview =
                    crate::preview::decode_preview(snapshot.document().landscape(), None, 0)
                        .string_err()?;
                let identity = snapshot.document().identity();
                let checksum = bytes[bytes.len() - 32..]
                    .try_into()
                    .map_err(|_| "Saved terrain has no checksum.")?;
                *output
                    .lock()
                    .map_err(|_| "Saved terrain preparation is unavailable.")? =
                    Some(TerrainRestore {
                        snapshot,
                        preview,
                        identity,
                        encoded_length: bytes.len(),
                        checksum,
                    });
                Ok(())
            })?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.pending = Some(Operation::Load { ticket, prepared });
            Ok::<(), String>(())
        })();
        self.terrain_panel.message = match attempt {
            Ok(()) => "Loading saved terrain…".to_owned(),
            Err(error) => {
                self.terrain_panel.editor.cancel_job();
                error
            }
        };
    }
    pub(super) fn save_terrain(&mut self) {
        if self.worker.busy() {
            self.terrain_panel.message =
                "Wait for the current terrain operation or cancel it first.".to_owned();
            return;
        }
        let result = (|| {
            let document = self
                .terrain_panel
                .editor
                .document()
                .cloned()
                .ok_or("Choose or generate terrain first.")?;
            let snapshot = TerrainSave::new(document)?;
            let bytes = snapshot.encode()?;
            let store = self.terrain_content_store(
                FILE_NAME,
                MAX_SAVED_BYTES,
                crate::terrain_editor::SAVED_TERRAIN_HEADER,
            )?;
            self.worker
                .save_content(store, bytes, |bytes| TerrainSave::decode(bytes).map(|_| ()))?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.pending = Some(Operation::Save(snapshot));
            Ok(())
        })();
        self.terrain_panel.message = match result {
            Ok(()) => "Saving terrain atomically in your user folder…".to_owned(),
            Err(error) => error,
        };
    }
    pub(in crate::desktop) fn accept_terrain_content(
        &mut self,
        ctx: &ui::Context,
        content: &Inspection,
    ) -> bool {
        if self.accept_family_storage_content(ctx, content) {
            return true;
        }
        if self.accept_named_terrain_content(ctx, content) {
            return true;
        }
        match content {
            Inspection::ContentLoaded { name, bytes }
                if name == FILE_NAME
                    && matches!(self.terrain_panel.pending, Some(Operation::Load { .. })) =>
            {
                let Some(Operation::Load { ticket, prepared }) = self.terrain_panel.pending.take()
                else {
                    unreachable!("checked terrain load owner")
                };
                // A late completion cannot select terrain after returning to a caller.
                if !matches!(
                    self.shell.view(),
                    View::Editor(EditorKind::Terrain) | View::LibraryFeature(EditorKind::Terrain)
                ) || self.terrain_panel.editor.pending() != Some(ticket)
                    || self.terrain_panel.editor.revision() != ticket.revision
                {
                    return true;
                }
                self.terrain_panel.editor.cancel_job();
                let attempt = (|| {
                    let Some(bytes) = bytes else {
                        return Ok(false);
                    };
                    let restore = prepared
                        .lock()
                        .map_err(|_| "Saved terrain preparation is unavailable.")?
                        .take()
                        .ok_or("Saved terrain was not prepared by its current worker request.")?;
                    if bytes.len() != restore.encoded_length
                        || bytes.get(bytes.len().saturating_sub(32)..)
                            != Some(restore.checksum.as_slice())
                    {
                        return Err(
                            "Saved terrain completion does not match its prepared snapshot."
                                .to_owned(),
                        );
                    }
                    self.terrain_panel.opening_import = false;
                    self.terrain_panel
                        .editor
                        .restore_saved(restore.snapshot.into_document());
                    self.terrain_panel.sync_settings();
                    self.accept_terrain_appearance(
                        ctx,
                        restore.preview,
                        restore.identity,
                        TerrainPreviewKind::Complete,
                    )?;
                    Ok::<bool, String>(true)
                })();
                self.terrain_panel.message = match attempt {
                    Ok(true) => {
                        "Saved terrain restored to the editor. Apply to use it in Setup.".to_owned()
                    }
                    Ok(false) => {
                        "No saved user terrain yet. Choose an original landscape or generate one."
                            .to_owned()
                    }
                    Err(error) => error,
                };
                true
            }
            Inspection::ContentSaved { name }
                if name == FILE_NAME
                    && matches!(self.terrain_panel.pending, Some(Operation::Save(_))) =>
            {
                let Some(Operation::Save(snapshot)) = self.terrain_panel.pending.take() else {
                    unreachable!("checked terrain save owner")
                };
                self.terrain_panel.editor.saved(snapshot.into_document());
                self.terrain_panel.message =
                    "Terrain saved. It can be restored after restarting.".to_owned();
                if std::mem::take(&mut self.terrain_panel.back_after_save) {
                    self.back();
                }
                true
            }
            _ => false,
        }
    }
}

//44424a/444be8 retain all five controllers, not merely the current complete
//landscape. This portable user record never writes the original Levels/start.dat.
pub(super) const FAMILY_FILE: &str = "terrain-family-v1.w2family";
const FAMILY_MAGIC: [u8; 8] = *b"W2TFAM\x1a\0";
const FAMILY_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct FamilySnapshot {
    pub(super) cards: [browser::FamilyCard; 5],
    pub(super) mono: [Option<Arc<MonoImage>>; 5],
}
impl FamilySnapshot {
    pub(super) fn encode(&self) -> Result<Vec<u8>, String> {
        use sha2::{Digest, Sha256};
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&FAMILY_MAGIC);
        bytes.extend_from_slice(&1u32.to_le_bytes());
        for (card, mono) in self.cards.iter().zip(&self.mono) {
            card.settings.validate()?;
            if card.preference > 2
                || card.raw_label.len() > 254
                || card.settings.use_drawing != card.drawing.is_some()
            {
                return Err("The retained terrain card is inconsistent.".to_owned());
            }
            let settings = &card.settings;
            bytes.extend_from_slice(&settings.shape_seed.to_le_bytes());
            bytes.extend_from_slice(&settings.decoration_seed.to_le_bytes());
            bytes.extend_from_slice(&settings.border_scalar.to_le_bytes());
            bytes.extend_from_slice(&[
                u8::from(settings.kind == TerrainKind::Cavern),
                settings.object_amount,
                settings.roughness[0],
                settings.roughness[1],
                card.preference,
            ]);
            for value in [
                settings.theme.as_bytes(),
                settings.water.as_bytes(),
                &card.raw_label,
            ] {
                bytes.push(value.len() as u8);
                bytes.extend_from_slice(value);
            }
            for (index, image) in [card.drawing.as_ref(), mono.as_ref()]
                .into_iter()
                .enumerate()
            {
                bytes.push(u8::from(image.is_some()));
                if let Some(image) = image {
                    let dimensions = [image.width, image.height];
                    if dimensions != [WIDTH as u16, HEIGHT as u16]
                        && (index == 0 || dimensions != [160, 58])
                    {
                        return Err(
                            "The retained terrain picture has unsupported dimensions.".to_owned()
                        );
                    }
                    if image.rows.len()
                        != usize::from(image.width).div_ceil(8) * usize::from(image.height)
                    {
                        return Err("The retained terrain picture is truncated.".to_owned());
                    }
                    bytes.extend_from_slice(&image.width.to_le_bytes());
                    bytes.extend_from_slice(&image.height.to_le_bytes());
                    bytes.extend_from_slice(&image.rows);
                }
            }
        }
        if bytes.len() > FAMILY_LIMIT - 32 {
            return Err("The terrain family exceeds 2 MiB.".to_owned());
        }
        bytes.extend_from_slice(&Sha256::digest(&bytes));
        Ok(bytes)
    }
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, String> {
        use sha2::{Digest, Sha256};
        if !(44..=FAMILY_LIMIT).contains(&bytes.len()) {
            return Err("The terrain family is truncated or oversized.".to_owned());
        }
        let (record, checksum) = bytes.split_at(bytes.len() - 32);
        if &Sha256::digest(record)[..] != checksum {
            return Err("The terrain family checksum is invalid.".to_owned());
        }
        let mut input = FamilyInput(record);
        if input.take(8)? != FAMILY_MAGIC || input.word()? != 1 {
            return Err(
                "The terrain family version is unsupported; saved data was retained.".to_owned(),
            );
        }
        let mut cards = Vec::with_capacity(5);
        let mut mono = Vec::with_capacity(5);
        for _ in 0..5 {
            let shape_seed = input.word()?;
            let decoration_seed = input.word()?;
            let border_scalar = input.word()?;
            let kind = match input.byte()? {
                0 => TerrainKind::Open,
                1 => TerrainKind::Cavern,
                _ => return Err("Invalid terrain family kind.".to_owned()),
            };
            let object_amount = input.byte()?;
            let roughness = [input.byte()?, input.byte()?];
            let preference = input.byte()?;
            if preference > 2 {
                return Err("Invalid terrain family preference.".to_owned());
            }
            let theme = std::str::from_utf8(input.string()?)
                .map_err(|_| "Invalid terrain theme text.")?
                .to_owned();
            let water = std::str::from_utf8(input.string()?)
                .map_err(|_| "Invalid terrain water text.")?
                .to_owned();
            let raw_label: Arc<[u8]> = Arc::from(input.string()?);
            if raw_label.len() > 254 {
                return Err("Invalid terrain family label length.".to_owned());
            }
            let drawing = input.image(false)?;
            mono.push(input.image(true)?);
            let settings = TerrainSettings {
                shape_seed,
                decoration_seed,
                border_scalar,
                kind,
                object_amount,
                roughness,
                use_drawing: drawing.is_some(),
                theme,
                water,
            };
            settings.validate()?;
            cards.push(browser::FamilyCard {
                settings,
                preference,
                drawing,
                raw_label,
            });
        }
        if !input.0.is_empty() {
            return Err("The terrain family contains trailing bytes.".to_owned());
        }
        Ok(Self {
            cards: cards.try_into().map_err(|_| "Invalid family card count.")?,
            mono: mono
                .try_into()
                .map_err(|_| "Invalid family picture count.")?,
        })
    }
}
struct FamilyInput<'a>(&'a [u8]);
impl<'a> FamilyInput<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8], String> {
        if size > self.0.len() {
            return Err("The terrain family contains a truncated field.".to_owned());
        }
        let (value, remaining) = self.0.split_at(size);
        self.0 = remaining;
        Ok(value)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn word(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<&'a [u8], String> {
        let size = usize::from(self.byte()?);
        self.take(size)
    }
    fn image(&mut self, thumbnail: bool) -> Result<Option<Arc<MonoImage>>, String> {
        match self.byte()? {
            0 => return Ok(None),
            1 => {}
            _ => return Err("Invalid terrain picture tag.".to_owned()),
        }
        let width = u16::from_le_bytes(self.take(2)?.try_into().unwrap());
        let height = u16::from_le_bytes(self.take(2)?.try_into().unwrap());
        if [width, height] != [WIDTH as u16, HEIGHT as u16]
            && (!thumbnail || [width, height] != [160, 58])
        {
            return Err("The retained terrain picture has unsupported dimensions.".to_owned());
        }
        let rows = self
            .take(usize::from(width).div_ceil(8) * usize::from(height))?
            .to_vec();
        Ok(Some(Arc::new(
            MonoImage::new(width, height, rows).string_err()?,
        )))
    }
}
pub(super) struct PreparedFamily {
    snapshot: FamilySnapshot,
    previews: [Option<crate::preview::PreviewImage>; 5],
    digest: [u8; 32],
}
pub(super) enum FamilyStorageOperation {
    Read {
        root: Option<PathBuf>,
        prepared: Arc<std::sync::Mutex<Option<PreparedFamily>>>,
    },
    Write,
}
impl DesktopShell {
    pub(super) fn load_initial_terrain_choices(&mut self) {
        if self.worker.busy() || self.terrain_panel.pending.is_some() {
            return;
        }
        if self.terrain_panel.family_load_attempted {
            self.original_load_terrain_choices();
            return;
        }
        self.terrain_panel.family_load_attempted = true;
        let attempt = (|| {
            let store = self.terrain_content_store(FAMILY_FILE, FAMILY_LIMIT, (FAMILY_MAGIC, 1))?;
            let prepared = Arc::new(std::sync::Mutex::new(None));
            let output = prepared.clone();
            self.worker.load_content(store, move |bytes| {
                use sha2::{Digest, Sha256};
                let snapshot = FamilySnapshot::decode(bytes)?;
                let mut previews = std::array::from_fn(|_| None);
                for (index, mono) in snapshot.mono.iter().enumerate() {
                    if let Some(mono) = mono {
                        previews[index] =
                            crate::terrain_generation::prepare_chooser_preview(mono, || Ok(()))?
                                .image;
                    }
                }
                *output
                    .lock()
                    .map_err(|_| "Terrain family preparation is unavailable.")? =
                    Some(PreparedFamily {
                        snapshot,
                        previews,
                        digest: Sha256::digest(bytes).into(),
                    });
                Ok(())
            })?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.pending = Some(Operation::FamilyStorage(Box::new(
                FamilyStorageOperation::Read {
                    root: self.selected_root.clone(),
                    prepared,
                },
            )));
            self.terrain_panel.message = "Restoring the five saved landscape choices…".to_owned();
            Ok::<_, String>(())
        })();
        if attempt.is_err() {
            self.original_load_terrain_choices();
        }
    }
    pub(super) fn save_terrain_family(&mut self) {
        if self.worker.busy() || self.terrain_panel.pending.is_some() {
            return;
        }
        let attempt = (|| {
            let browser = self
                .terrain_panel
                .start_browser
                .as_ref()
                .ok_or("No landscape choices to retain.")?;
            if browser.root != self.selected_root {
                return Err("The terrain family belongs to another data folder.".to_owned());
            }
            let snapshot = FamilySnapshot {
                cards: browser.cards.clone(),
                mono: browser.mono.clone(),
            };
            let bytes = snapshot.encode()?;
            let store = self.terrain_content_store(FAMILY_FILE, FAMILY_LIMIT, (FAMILY_MAGIC, 1))?;
            self.worker.save_content(store, bytes, |bytes| {
                FamilySnapshot::decode(bytes).map(|_| ())
            })?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.pending = Some(Operation::FamilyStorage(Box::new(
                FamilyStorageOperation::Write,
            )));
            self.terrain_panel.family_dirty = false;
            Ok::<_, String>(())
        })();
        if let Err(error) = attempt {
            self.terrain_panel.family_storage_blocked = true;
            self.terrain_panel.message =
                format!("{error} Landscape choices remain available for this run.");
        }
    }
    fn accept_family_storage_content(&mut self, ctx: &ui::Context, content: &Inspection) -> bool {
        let name = match content {
            Inspection::ContentLoaded { name, .. } | Inspection::ContentSaved { name } => name,
            _ => return false,
        };
        if name != FAMILY_FILE
            || !matches!(
                self.terrain_panel.pending,
                Some(Operation::FamilyStorage(_))
            )
        {
            return false;
        }
        let Some(Operation::FamilyStorage(operation)) = self.terrain_panel.pending.take() else {
            unreachable!()
        };
        match (*operation, content) {
            (FamilyStorageOperation::Write, Inspection::ContentSaved { .. }) => {
                if std::mem::take(&mut self.terrain_panel.back_after_save) {
                    self.back();
                }
            }
            (
                FamilyStorageOperation::Read { root, prepared },
                Inspection::ContentLoaded { bytes, .. },
            ) => {
                if root != self.selected_root || !self.in_terrain_editor() {
                    return true;
                }
                let result = (|| {
                    use sha2::{Digest, Sha256};
                    let Some(bytes) = bytes else {
                        return Ok(false);
                    };
                    let prepared = prepared
                        .lock()
                        .map_err(|_| "Terrain family preparation is unavailable.")?
                        .take()
                        .ok_or("Terrain family was not prepared by its current request.")?;
                    if prepared.digest != <[u8; 32]>::from(Sha256::digest(bytes)) {
                        return Err("Terrain family changed after preparation.".to_owned());
                    }
                    let mut textures = std::array::from_fn(|_| None);
                    for (index, image) in prepared.previews.into_iter().enumerate() {
                        if let Some(image) = image {
                            let size = [usize::from(image.width), usize::from(image.height)];
                            if size
                                .iter()
                                .all(|side| *side <= ctx.input(|input| input.max_texture_side))
                            {
                                textures[index] = Some(ctx.load_texture(
                                    format!("retained-terrain-family-{index}"),
                                    ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
                                    ui::TextureOptions::NEAREST,
                                ));
                            }
                        }
                    }
                    self.terrain_panel.start_browser = Some(browser::StartBrowser {
                        root,
                        identity: prepared.digest,
                        choices: None,
                        cards: prepared.snapshot.cards,
                        mono: prepared.snapshot.mono,
                        textures,
                    });
                    self.terrain_panel.family_dirty = false;
                    Ok::<_, String>(true)
                })();
                match result {
                    Ok(true) => {
                        self.terrain_panel.message = "Five saved landscape choices restored. Setup is unchanged until Apply.".to_owned();
                        if self.terrain_panel.opening_controller
                            || (self.terrain_panel.frontend.browser
                                && self.terrain_panel.frontend.browser_requested)
                        {
                            self.terrain_panel.opening_controller = false;
                            self.choose_start_terrain(0);
                        }
                    }
                    Ok(false) => self.original_load_terrain_choices(),
                    Err(error) => {
                        self.terrain_panel.family_storage_blocked = true;
                        self.terrain_panel.message = error;
                        self.original_load_terrain_choices();
                    }
                }
            }
            _ => {
                self.terrain_panel.message =
                    "Terrain family completion has the wrong operation.".to_owned();
            }
        }
        true
    }
}
