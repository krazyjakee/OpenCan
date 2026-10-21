//! Original named terrain operations (4415df..445378), backed by guarded user
//! storage. Container layout is portable; game/Levels remains read-only.
use super::*;
use crate::StringErr;
use sha2::{Digest, Sha256};

pub(super) const FILE: &str = "terrain-library-v1.w2terrains";
const MAGIC: [u8; 8] = *b"W2TLIB\x1a\0";
const LIMIT: usize = 32 * 1024 * 1024;
const ENTRIES: usize = 64;

#[derive(Clone, Default)]
pub(super) struct Library {
    pub(super) entries: Vec<(String, Arc<[u8]>)>,
}

// 441673 accepts CRT alphanumeric bytes, then spaces after the first byte.
// This explicit C-locale profile accepts no path separators or punctuation.
pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .enumerate()
            .all(|(i, byte)| byte.is_ascii_alphanumeric() || (i > 0 && byte == b' '))
}
impl Library {
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|(key, _)| key.eq_ignore_ascii_case(name))
    }
    fn insert(&mut self, name: String, snapshot: &TerrainSave) -> Result<(), String> {
        if !valid_name(&name) {
            return Err(
                "Use 1–32 letters or digits; spaces may follow the first character.".to_owned(),
            );
        }
        let value = Arc::from(snapshot.encode()?);
        if let Some(index) = self.find(&name) {
            self.entries[index] = (name, value);
        } else {
            if self.entries.len() == ENTRIES {
                return Err("The user terrain library contains 64 terrains.".to_owned());
            }
            self.entries.push((name, value));
        }
        self.entries
            .sort_by_key(|(name, _)| name.to_ascii_lowercase());
        Ok(())
    }
    pub(super) fn encode(&self) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        for (name, terrain) in &self.entries {
            bytes.push(name.len() as u8);
            bytes.extend_from_slice(name.as_bytes());
            bytes.extend_from_slice(&(terrain.len() as u32).to_le_bytes());
            bytes.extend_from_slice(terrain);
            if bytes.len() > LIMIT - 32 {
                return Err("The user terrain library exceeds 32 MiB.".to_owned());
            }
        }
        bytes.extend_from_slice(&Sha256::digest(&bytes));
        Ok(bytes)
    }
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, String> {
        if !(46..=LIMIT).contains(&bytes.len()) {
            return Err("The terrain library is truncated or exceeds 32 MiB.".to_owned());
        }
        let (record, checksum) = bytes.split_at(bytes.len() - 32);
        if &Sha256::digest(record)[..] != checksum {
            return Err("The terrain library checksum is invalid.".to_owned());
        }
        let mut remaining = record;
        fn take<'a>(remaining: &mut &'a [u8], size: usize) -> Result<&'a [u8], String> {
            if size > remaining.len() {
                return Err("The terrain library contains a truncated entry.".to_owned());
            }
            let (value, rest) = remaining.split_at(size);
            *remaining = rest;
            Ok(value)
        }
        if take(&mut remaining, 8)? != MAGIC || take(&mut remaining, 4)? != 1u32.to_le_bytes() {
            return Err(
                "The terrain library format is unsupported; saved data was retained.".to_owned(),
            );
        }
        let count = u16::from_le_bytes(take(&mut remaining, 2)?.try_into().unwrap()) as usize;
        if count > ENTRIES {
            return Err("The terrain library contains too many entries.".to_owned());
        }
        let mut library = Self::default();
        for _ in 0..count {
            let length = take(&mut remaining, 1)?[0] as usize;
            let name = std::str::from_utf8(take(&mut remaining, length)?)
                .map_err(|_| "Invalid terrain name.")?
                .to_owned();
            if !valid_name(&name) || library.find(&name).is_some() {
                return Err("The terrain library has an invalid or duplicate name.".to_owned());
            }
            let size = u32::from_le_bytes(take(&mut remaining, 4)?.try_into().unwrap()) as usize;
            let terrain = take(&mut remaining, size)?;
            TerrainSave::decode(terrain)?;
            library.entries.push((name, Arc::from(terrain)));
        }
        if !remaining.is_empty() {
            return Err("The terrain library has trailing bytes.".to_owned());
        }
        library
            .entries
            .sort_by_key(|(name, _)| name.to_ascii_lowercase());
        Ok(library)
    }
}

#[derive(Default)]
pub(super) struct LibraryPanel {
    pub(super) loaded: bool,
    pub(super) attempted: bool,
    pub(super) content: Library,
    pub(super) name: String,
    pub(super) selected: Option<String>,
    pub(super) confirmation: Option<Confirmation>,
    pub(super) name_dialog: Option<String>,
    pub(super) name_error: String,
    pub(super) name_attention: bool,
    pub(super) restore_name_focus: bool,
    pub(super) restore_save: bool,
}
pub(super) enum Confirmation {
    Replace { name: String, snapshot: TerrainSave },
    Delete(String),
}
pub(super) struct ReadResult {
    library: Library,
    restore: Option<TerrainRestore>,
    digest: [u8; 32],
}
pub(super) enum LibraryOperation {
    Read {
        ticket: Option<GenerationTicket>,
        prepared: Arc<std::sync::Mutex<Option<ReadResult>>>,
    },
    Write {
        content: Library,
        selected: Option<String>,
        snapshot: Option<TerrainSave>,
    },
}
impl DesktopShell {
    pub(super) fn terrain_write_pending(&self) -> bool {
        matches!(self.terrain_panel.pending.as_ref(), Some(Operation::FamilyStorage(operation)) if matches!(operation.as_ref(), storage::FamilyStorageOperation::Write))
            || matches!(self.terrain_panel.pending, Some(Operation::Save(_)))
            || matches!(
            self.terrain_panel.pending.as_ref(), Some(Operation::Library(operation)) if matches!(operation.as_ref(), LibraryOperation::Write { .. }))
    }
    pub(super) fn read_named_terrains(&mut self, selected: Option<String>) {
        if self.worker.busy() || self.terrain_panel.pending.is_some() {
            return;
        }
        self.terrain_panel.library.attempted = true;
        let attempt = (|| {
            let store = self.terrain_content_store(FILE, LIMIT, (MAGIC, 1))?;
            let ticket = if selected.is_some() {
                Some(self.terrain_panel.editor.begin_generation()?)
            } else {
                None
            };
            let prepared = Arc::new(std::sync::Mutex::new(None));
            let output = prepared.clone();
            self.worker.load_content(store, move |bytes| {
                let library = Library::decode(bytes)?;
                let restore = selected
                    .map(|name| {
                        let index = library
                            .find(&name)
                            .ok_or("The selected terrain no longer exists in the saved library.")?;
                        let encoded = &library.entries[index].1;
                        let snapshot = TerrainSave::decode(encoded)?;
                        let preview = crate::preview::decode_preview(
                            snapshot.document().landscape(),
                            None,
                            0,
                        )
                        .string_err()?;
                        Ok::<_, String>(TerrainRestore {
                            identity: snapshot.document().identity(),
                            snapshot,
                            preview,
                            encoded_length: encoded.len(),
                            checksum: encoded[encoded.len() - 32..].try_into().unwrap(),
                        })
                    })
                    .transpose()?;
                *output
                    .lock()
                    .map_err(|_| "Terrain library preparation is unavailable.")? =
                    Some(ReadResult {
                        library,
                        restore,
                        digest: Sha256::digest(bytes).into(),
                    });
                Ok(())
            })?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.pending =
                Some(Operation::Library(Box::new(LibraryOperation::Read {
                    ticket,
                    prepared,
                })));
            Ok::<_, String>(())
        })();
        self.terrain_panel.message = match attempt {
            Ok(()) => "Loading the named terrain library…".to_owned(),
            Err(error) => {
                self.terrain_panel.editor.cancel_job();
                error
            }
        };
    }
    pub(super) fn open_named_terrain_name(&mut self) {
        self.terrain_panel.library.name_dialog = Some(self.terrain_panel.library.name.clone());
        self.terrain_panel.library.name_error.clear();
        self.terrain_panel.library.name_attention = false;
    }

    pub(super) fn dismiss_named_terrain_attention(&mut self) {
        self.terrain_panel.library.name_attention = false;
        self.terrain_panel.library.restore_name_focus = true;
    }

    pub(super) fn cancel_named_terrain_name(&mut self) {
        if self.terrain_panel.library.name_attention {
            self.dismiss_named_terrain_attention();
            return;
        }
        if self.terrain_panel.library.name_dialog.take().is_some() {
            self.terrain_panel.library.name_error.clear();
            self.terrain_panel.library.restore_save = true;
            // Dialog139 button2 is configured with fixed event21 (441989).
            self.request_frontend_waveform(21);
        }
    }

    pub(super) fn accept_named_terrain_name(&mut self) {
        if self.worker.busy()
            || self.terrain_panel.pending.is_some()
            || self.terrain_panel.library.name_attention
        {
            return;
        }
        let Some(name) = self.terrain_panel.library.name_dialog.as_ref() else {
            return;
        };
        if !valid_name(name) {
            self.request_frontend_waveform(0);
            self.terrain_panel.library.name_error =
                "Use 1–32 letters or digits; spaces may follow the first character.".to_owned();
            //4416f0 admits the shared222 error only after invalid validation;
            //43919a requests fixed15 once at that admission, never on redraw.
            self.terrain_panel.library.name_attention = true;
            self.request_frontend_waveform(15);
            return;
        }
        self.terrain_panel.library.name = name.clone();
        self.terrain_panel.library.name_dialog = None;
        self.terrain_panel.library.name_error.clear();
        self.terrain_panel.library.restore_save = true;
        // Admit the storage/overwrite intent before optional audio can borrow
        // its worker. Dialog139 button1 is configured with fixed event0.
        self.request_named_terrain_save();
        self.request_frontend_waveform(0);
    }

    pub(super) fn request_named_terrain_save(&mut self) {
        if self.worker.busy() || !self.terrain_panel.library.loaded {
            return;
        }
        let attempt = (|| {
            let name = self.terrain_panel.library.name.clone();
            if !valid_name(&name) {
                return Err(
                    "Use 1–32 letters or digits; spaces may follow the first character.".to_owned(),
                );
            }
            let snapshot = TerrainSave::new(
                self.terrain_panel
                    .editor
                    .document()
                    .cloned()
                    .ok_or("Choose or generate terrain first.")?,
            )?;
            if self.terrain_panel.library.content.find(&name).is_some() {
                self.terrain_panel.library.confirmation =
                    Some(Confirmation::Replace { name, snapshot });
            } else {
                self.write_named_terrain(name, Some(snapshot))?;
            }
            Ok::<_, String>(())
        })();
        if let Err(error) = attempt {
            self.terrain_panel.message = error;
        }
    }
    fn write_named_terrain(
        &mut self,
        name: String,
        snapshot: Option<TerrainSave>,
    ) -> Result<(), String> {
        let mut content = self.terrain_panel.library.content.clone();
        let selected = if let Some(snapshot) = &snapshot {
            content.insert(name.clone(), snapshot)?;
            Some(name)
        } else {
            let index = content.find(&name).ok_or("Select a saved terrain first.")?;
            content.entries.remove(index);
            None
        };
        let store = self.terrain_content_store(FILE, LIMIT, (MAGIC, 1))?;
        self.worker
            .save_content(store, content.encode()?, |bytes| {
                Library::decode(bytes).map(|_| ())
            })?;
        self.worker.bind_owner(self.job_owner_stamp());
        self.terrain_panel.pending = Some(Operation::Library(Box::new(LibraryOperation::Write {
            content,
            selected,
            snapshot,
        })));
        self.terrain_panel.message = "Saving the named terrain library…".to_owned();
        Ok(())
    }
    pub(super) fn request_named_terrain_delete(&mut self) {
        if self.worker.busy()
            || self.terrain_panel.pending.is_some()
            || self.terrain_panel.library.confirmation.is_some()
        {
            return;
        }
        if let Some(name) = self.terrain_panel.library.selected.clone() {
            //4451a0 queues25 before opening327. Its Yes20 and No25 are
            //separate configured confirmation actions.
            self.request_frontend_waveform(25);
            self.terrain_panel.library.confirmation = Some(Confirmation::Delete(name));
        }
    }

    pub(super) fn confirm_named_terrain(&mut self, accepted: bool) {
        let Some(confirmation) = self.terrain_panel.library.confirmation.take() else {
            return;
        };
        if !accepted {
            self.request_frontend_waveform(25);
            return;
        }
        // 4451a0 draws random speech before deletion; 444e1f opens the name dialog with 25.
        let result = match confirmation {
            Confirmation::Replace { name, snapshot } => {
                self.write_named_terrain(name, Some(snapshot))
            }
            Confirmation::Delete(name) => {
                self.request_frontend_waveform(20);
                self.write_named_terrain(name, None)
            }
        };
        if let Err(error) = result {
            self.terrain_panel.message = error;
        }
    }
    pub(super) fn accept_named_terrain_content(
        &mut self,
        ctx: &ui::Context,
        content: &Inspection,
    ) -> bool {
        let name = match content {
            Inspection::ContentLoaded { name, .. } | Inspection::ContentSaved { name } => name,
            _ => return false,
        };
        if name != FILE || !matches!(self.terrain_panel.pending, Some(Operation::Library(_))) {
            return false;
        }
        let Some(Operation::Library(operation)) = self.terrain_panel.pending.take() else {
            unreachable!()
        };
        let attempt = (|| {
            match (*operation, content) {
                (
                    LibraryOperation::Read { ticket, prepared },
                    Inspection::ContentLoaded { bytes, .. },
                ) => {
                    if !matches!(
                        self.shell.view(),
                        View::Editor(EditorKind::Terrain)
                            | View::LibraryFeature(EditorKind::Terrain)
                    ) || ticket.is_some_and(|ticket| {
                        self.terrain_panel.editor.pending() != Some(ticket)
                            || self.terrain_panel.editor.revision() != ticket.revision
                    }) {
                        return Ok(());
                    }
                    if ticket.is_some() {
                        self.terrain_panel.editor.cancel_job();
                    }
                    let result = prepared
                        .lock()
                        .map_err(|_| "Terrain library preparation is unavailable.")?
                        .take();
                    let library = if let Some(bytes) = bytes {
                        let result = result
                            .ok_or("The terrain library was not prepared by this request.")?;
                        if result.digest != <[u8; 32]>::from(Sha256::digest(bytes)) {
                            return Err(
                                "Terrain library completion changed after preparation.".to_owned()
                            );
                        }
                        if let Some(restore) = result.restore {
                            let image = restore
                                .preview
                                .image
                                .as_ref()
                                .ok_or("The selected terrain has no image.")?;
                            if usize::from(image.width).max(usize::from(image.height))
                                > ctx.input(|input| input.max_texture_side)
                            {
                                return Err("This display cannot show the selected terrain. Previous terrain retained.".to_owned());
                            }
                            self.terrain_panel
                                .editor
                                .restore_saved(restore.snapshot.into_document());
                            self.accept_terrain_appearance(
                                ctx,
                                restore.preview,
                                restore.identity,
                                TerrainPreviewKind::Complete,
                            )?;
                            self.terrain_panel.opening_import = false;
                            self.terrain_panel.sync_settings();
                        }
                        result.library
                    } else {
                        Library::default()
                    };
                    self.terrain_panel.library.content = library;
                    self.terrain_panel.library.loaded = true;
                    if self
                        .terrain_panel
                        .library
                        .selected
                        .as_ref()
                        .is_some_and(|name| self.terrain_panel.library.content.find(name).is_none())
                    {
                        self.terrain_panel.library.selected = None;
                    }
                    self.terrain_panel.message =
                        "Named terrain library loaded. Apply selects a loaded landscape for Setup."
                            .to_owned();
                }
                (
                    LibraryOperation::Write {
                        content,
                        selected,
                        snapshot,
                    },
                    Inspection::ContentSaved { .. },
                ) => {
                    self.terrain_panel.library.content = content;
                    self.terrain_panel.library.selected = selected;
                    if let Some(snapshot) = snapshot {
                        self.terrain_panel.editor.saved(snapshot.into_document());
                    }
                    self.terrain_panel.message = "Named terrain library saved.".to_owned();
                    if std::mem::take(&mut self.terrain_panel.back_after_save) {
                        self.back();
                    }
                }
                _ => return Err("Terrain library completion has the wrong operation.".to_owned()),
            }
            Ok::<_, String>(())
        })();
        if let Err(error) = attempt {
            self.terrain_panel.message = error;
            self.terrain_panel.editor.cancel_job();
        }
        true
    }
}
