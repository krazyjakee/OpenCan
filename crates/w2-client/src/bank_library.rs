//! Native user sound banks. Supplied metadata/audio remain read-only references.
//! Assignments use checked ST1 directory names; phrase order is never a cue ID.

use crate::bank_catalogue::BankCatalogue;
use crate::editor_history::History;
use std::collections::BTreeMap;
use std::sync::Arc;
use w2_assets::AssetPath;

mod codec;
mod store;
mod wav;
pub use store::BankStore;
pub use wav::{PcmInfo, validate_pcm_wav};

mod resolver;
use crate::StringErr;
pub use resolver::BankAudioResolver;

pub const FILE_NAME: &str = "sound-banks-v1.w2lib";
pub const MAX_LIBRARY_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_SOUND_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_BANKS: usize = 64;
pub const MAX_PHRASES: usize = 256;

#[cfg(test)]
pub(crate) mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SoundKind {
    Speech,
    Effect,
}
impl SoundKind {
    pub fn directory(self) -> &'static str {
        match self {
            Self::Speech => "Speech",
            Self::Effect => "Effects",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phrase {
    pub name: String,
    pub filename: String,
    pub description: String,
    pub kind: SoundKind,
}

/// Native bank edits can retain a supplied source, replace it with owned user
/// bytes, or explicitly remove it. No edit writes a WAV into the installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sound {
    Original(AssetPath),
    User(Arc<[u8]>),
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserBank {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) phrases: Vec<Phrase>,
    pub(crate) sounds: BTreeMap<(SoundKind, String), Sound>,
    pub(crate) originals: BTreeMap<(SoundKind, String), AssetPath>,
    pub(crate) catalogue_bytes: Arc<[u8]>,
}
impl UserBank {
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Stable native ST1 name; a display rename cannot silently reassign teams
    /// or shadow a supplied bank with the same human-readable name.
    pub fn assignment_name(&self) -> String {
        format!("W2B-{:016X}", self.id)
    }
    pub fn phrases(&self) -> &[Phrase] {
        &self.phrases
    }
    pub fn sound(&self, kind: SoundKind, filename: &str) -> Option<&Sound> {
        self.sounds.get(&(kind, filename.to_ascii_lowercase()))
    }
    pub fn original_sound(&self, kind: SoundKind, filename: &str) -> Option<&AssetPath> {
        self.originals.get(&(kind, filename.to_ascii_lowercase()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BankLibrary {
    pub(crate) next_id: u64,
    pub(crate) banks: Vec<UserBank>,
}
impl Default for BankLibrary {
    fn default() -> Self {
        Self {
            next_id: 1,
            banks: Vec::new(),
        }
    }
}
impl BankLibrary {
    pub fn banks(&self) -> &[UserBank] {
        &self.banks
    }
    pub fn bank(&self, id: u64) -> Result<&UserBank, String> {
        self.banks
            .iter()
            .find(|bank| bank.id == id)
            .ok_or_else(|| "Choose a sound bank first.".to_owned())
    }
    pub fn named(&self, name: &str) -> Option<&UserBank> {
        validate_bank_name(name).ok()?;
        let key = name.to_lowercase();
        self.banks
            .iter()
            .find(|bank| bank.assignment_name().to_lowercase() == key)
    }
    pub fn bank_choices(&self) -> Vec<String> {
        self.banks.iter().map(UserBank::assignment_name).collect()
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        codec::decode(bytes)
    }
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        codec::encode(self)
    }
    fn name_available(&self, name: &str, except: Option<u64>) -> Result<(), String> {
        validate_bank_name(name)?;
        let key = name.to_lowercase();
        if key == "default" {
            return Err("Default is reserved for the supplied fallback bank. Choose a distinct user bank name.".to_owned());
        }
        if self
            .banks
            .iter()
            .any(|b| Some(b.id) != except && b.name.to_lowercase() == key)
        {
            return Err(
                "A saved or working bank already uses that name (case-insensitive).".to_owned(),
            );
        }
        Ok(())
    }
    fn sound_bytes(&self) -> usize {
        self.banks
            .iter()
            .flat_map(|bank| bank.sounds.values())
            .map(|sound| match sound {
                Sound::User(bytes) => bytes.len(),
                _ => 0,
            })
            .sum()
    }
    fn encoded_size(&self) -> usize {
        30usize.saturating_add(
            self.banks
                .iter()
                .map(|bank| {
                    let header = 18usize
                        .saturating_add(bank.name.len())
                        .saturating_add(bank.catalogue_bytes.len());
                    header.saturating_add(
                        bank.phrases
                            .iter()
                            .map(|p| {
                                let sound = match bank.sound(p.kind, &p.filename) {
                                    Some(Sound::User(b)) => 4 + b.len(),
                                    Some(Sound::Original(path)) => 4 + path.as_str().len(),
                                    _ => 0,
                                };
                                18usize
                                    .saturating_add(p.name.len())
                                    .saturating_add(p.filename.len())
                                    .saturating_add(p.description.len())
                                    .saturating_add(sound)
                                    .saturating_add(
                                        bank.original_sound(p.kind, &p.filename)
                                            .map_or(0, |p| p.as_str().len()),
                                    )
                            })
                            .sum::<usize>(),
                    )
                })
                .sum::<usize>(),
        )
    }
}

pub fn validate_bank_name(name: &str) -> Result<(), String> {
    let encoded = w2_formats::legacy_text::encode_windows1252(name).string_err()?;
    if encoded.is_empty() || encoded.len() > 32 {
        return Err(
            "A bank name needs 1–32 Windows-1252 bytes in one safe directory component.".to_owned(),
        );
    }
    let path = AssetPath::parse(name).string_err()?;
    if path.as_str().contains('/') {
        return Err("Choose one bank name, without separators.".to_owned());
    }
    Ok(())
}
pub fn validate_filename(name: &str) -> Result<(), String> {
    let path = AssetPath::parse(name).string_err()?;
    if path.as_str().contains('/')
        || !name.to_ascii_lowercase().ends_with(".wav")
        || name.len() > 255
    {
        return Err("A phrase needs one safe WAV filename.".to_owned());
    }
    Ok(())
}
fn text(value: &str, max: usize) -> Result<(), String> {
    if value.len() > max || value.chars().any(|c| c.is_control()) {
        return Err("Phrase text exceeds its bound or contains control characters.".to_owned());
    }
    Ok(())
}

/// Snapshot memory: copied metadata per library, shared allocations once.
fn retained_bytes<'a>(libraries: impl Iterator<Item = &'a BankLibrary>) -> usize {
    let mut seen = std::collections::BTreeSet::new();
    libraries
        .map(|library| {
            // Count copied metadata every time and retained immutable byte
            // allocations once. A catalogue is shared just like an audio clip.
            let catalogue_bytes: usize =
                library.banks.iter().map(|b| b.catalogue_bytes.len()).sum();
            let mut cost = library.encoded_size() - library.sound_bytes() - catalogue_bytes;
            for bank in &library.banks {
                if seen.insert(bank.catalogue_bytes.as_ptr() as usize) {
                    cost += bank.catalogue_bytes.len();
                }
                for sound in bank.sounds.values() {
                    if let Sound::User(bytes) = sound
                        && seen.insert(bytes.as_ptr() as usize)
                    {
                        cost += bytes.len();
                    }
                }
                cost += bank
                    .sounds
                    .keys()
                    .chain(bank.originals.keys())
                    .map(|(_, key)| key.len())
                    .sum::<usize>();
            }
            cost
        })
        .sum()
}

/// Undo shares immutable audio allocations. Saving acknowledges only its captured
/// snapshot; a failed/interrupted save cannot advance the Cancel baseline.
#[derive(Clone, Debug)]
pub struct BankEditor {
    saved: BankLibrary,
    working: BankLibrary,
    history: History<BankLibrary, 32>,
}
impl BankEditor {
    pub fn new(library: BankLibrary) -> Self {
        Self {
            saved: library.clone(),
            working: library,
            history: History::default(),
        }
    }
    pub fn library(&self) -> &BankLibrary {
        &self.working
    }
    pub fn saved_library(&self) -> &BankLibrary {
        &self.saved
    }
    pub fn dirty(&self) -> bool {
        self.working != self.saved
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    fn change<T>(
        &mut self,
        f: impl FnOnce(&mut BankLibrary) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut next = self.working.clone();
        let result = f(&mut next)?;
        if next.encoded_size() > MAX_LIBRARY_BYTES {
            return Err(
                "The edited sound bank library exceeds 32 MiB; prior edits retained.".to_owned(),
            );
        }
        if self.history.commit(&mut self.working, next) {
            // Share repeated sounds, but do not retain 32 distinct 16-MiB edits.
            let (working, saved) = (&self.working, &self.saved);
            self.history.evict_oldest_while(|stack| {
                stack.len() > 1
                    && retained_bytes(stack.iter().chain([working, saved])) > 64 * 1024 * 1024
            });
        }
        Ok(result)
    }
    pub fn create(
        &mut self,
        name: &str,
        catalogue: &BankCatalogue,
        original_bank: &str,
    ) -> Result<u64, String> {
        self.change(|library| {
            library.name_available(name, None)?;
            if library.banks.len() >= MAX_BANKS {
                return Err("The user library holds at most 64 banks.".to_owned());
            }
            if !original_bank.is_empty() {
                validate_bank_name(original_bank)?;
            }
            let mut phrases = Vec::new();
            let mut sounds = BTreeMap::new();
            let mut originals = BTreeMap::new();
            for cue in catalogue.cues() {
                let filename = cue.wav_filename.as_str();
                validate_filename(filename)?;
                let key = (SoundKind::Speech, filename.to_ascii_lowercase());
                if sounds.contains_key(&key) {
                    return Err("The catalogue contains duplicate phrase filenames.".to_owned());
                }
                phrases.push(Phrase {
                    name: cue.name.clone(),
                    filename: filename.to_owned(),
                    description: cue.description.clone(),
                    kind: SoundKind::Speech,
                });
                let path = cue
                    .preview_paths(original_bank)?
                    .selected
                    .unwrap_or(cue.preview_paths("")?.default);
                originals.insert(key.clone(), path.clone());
                sounds.insert(key, Sound::Original(path));
            }
            let id = library.next_id;
            library.next_id = id.checked_add(1).ok_or("Bank identity space exhausted.")?;
            library.banks.push(UserBank {
                id,
                name: name.to_owned(),
                phrases,
                sounds,
                originals,
                catalogue_bytes: Arc::from(catalogue.raw_bytes()),
            });
            Ok(id)
        })
    }
    #[cfg(test)]
    pub fn rename(&mut self, id: u64, name: &str) -> Result<(), String> {
        self.change(|library| {
            library.name_available(name, Some(id))?;
            library
                .banks
                .iter_mut()
                .find(|b| b.id == id)
                .ok_or("Choose a bank first.")?
                .name = name.to_owned();
            Ok(())
        })
    }
    pub fn duplicate(&mut self, id: u64, name: &str) -> Result<u64, String> {
        self.change(|library| {
            library.name_available(name, None)?;
            if library.banks.len() >= MAX_BANKS {
                return Err("The bank library is full.".to_owned());
            }
            let mut bank = library.bank(id)?.clone();
            bank.id = library.next_id;
            bank.name = name.to_owned();
            library.next_id = library
                .next_id
                .checked_add(1)
                .ok_or("Bank identity space exhausted.")?;
            let id = bank.id;
            library.banks.push(bank);
            Ok(id)
        })
    }
    pub fn delete(&mut self, id: u64) -> Result<(), String> {
        self.change(|library| {
            library.bank(id)?;
            library.banks.retain(|b| b.id != id);
            Ok(())
        })
    }
    /// Save-As over an existing bank preserves that target's native identity,
    /// so its teams keep the same assignment after the atomic library save.
    pub fn copy_over(&mut self, source: u64, target: u64) -> Result<(), String> {
        self.change(|library| {
            if source == target {
                return Err(
                    "Choose another bank name for a copy; save normally to update this bank."
                        .to_owned(),
                );
            }
            let mut copied = library.bank(source)?.clone();
            let at = library
                .banks
                .iter()
                .position(|b| b.id == target)
                .ok_or("The target bank is no longer available.")?;
            copied.id = target;
            copied.name = library.banks[at].name.clone();
            library.banks[at] = copied;
            Ok(())
        })
    }
    pub fn edit_metadata(
        &mut self,
        id: u64,
        bank_name: &str,
        index: usize,
        name: &str,
        description: &str,
    ) -> Result<(), String> {
        text(name, 255)?;
        text(description, 4096)?;
        self.change(|library| {
            library.name_available(bank_name, Some(id))?;
            let bank = library
                .banks
                .iter_mut()
                .find(|b| b.id == id)
                .ok_or("Choose a bank first.")?;
            bank.name = bank_name.to_owned();
            if let Some(p) = bank.phrases.get_mut(index) {
                p.name = name.to_owned();
                p.description = description.to_owned();
            }
            Ok(())
        })
    }
    pub fn add_effect(&mut self, id: u64, filename: &str, name: &str) -> Result<(), String> {
        validate_filename(filename)?;
        text(name, 255)?;
        self.change(|library| {
            let bank = library
                .banks
                .iter_mut()
                .find(|b| b.id == id)
                .ok_or("Choose a bank first.")?;
            if bank.phrases.len() >= MAX_PHRASES {
                return Err("The bank has too many phrases.".to_owned());
            }
            let key = (SoundKind::Effect, filename.to_ascii_lowercase());
            if bank.sounds.contains_key(&key) {
                return Err("This effect already exists in the bank.".to_owned());
            }
            bank.phrases.push(Phrase {
                name: name.to_owned(),
                filename: filename.to_owned(),
                description: String::new(),
                kind: SoundKind::Effect,
            });
            let path = AssetPath::parse(&format!("Data/Wav/Effects/{filename}")).string_err()?;
            bank.originals.insert(key.clone(), path.clone());
            bank.sounds.insert(key, Sound::Original(path));
            Ok(())
        })
    }
    pub fn replace_sound(
        &mut self,
        id: u64,
        index: usize,
        bytes: Vec<u8>,
    ) -> Result<PcmInfo, String> {
        let info = validate_pcm_wav(&bytes)?;
        let bytes: Arc<[u8]> = Arc::from(bytes);
        self.change(|library| {
            let total = library.sound_bytes();
            let bank = library.banks.iter_mut().find(|b| b.id == id).ok_or("Choose a bank first.")?;
            let phrase = bank.phrases.get(index).ok_or("Choose a phrase first.")?;
            let key = (phrase.kind, phrase.filename.to_ascii_lowercase());
            let previous = match bank.sounds.get(&key) { Some(Sound::User(b)) => b.len(), _ => 0 };
            if total - previous + bytes.len() > MAX_LIBRARY_BYTES - 256 * 1024 {
                return Err("User audio exceeds the library's 32 MiB bound. Remove a sound before replacing it.".to_owned());
            }
            bank.sounds.insert(key, Sound::User(bytes)); Ok(info)
        })
    }
    pub fn remove_sound(&mut self, id: u64, index: usize) -> Result<(), String> {
        self.change(|library| {
            let bank = library
                .banks
                .iter_mut()
                .find(|b| b.id == id)
                .ok_or("Choose a bank first.")?;
            let phrase = bank.phrases.get(index).ok_or("Choose a phrase first.")?;
            bank.sounds.insert(
                (phrase.kind, phrase.filename.to_ascii_lowercase()),
                Sound::Missing,
            );
            Ok(())
        })
    }
    pub fn restore_original_sound(&mut self, id: u64, index: usize) -> Result<(), String> {
        self.change(|library| {
            let bank = library
                .banks
                .iter_mut()
                .find(|b| b.id == id)
                .ok_or("Choose a bank first.")?;
            let phrase = bank.phrases.get(index).ok_or("Choose a phrase first.")?;
            let key = (phrase.kind, phrase.filename.to_ascii_lowercase());
            let original = bank
                .originals
                .get(&key)
                .ok_or("The original sound reference is unavailable.")?
                .clone();
            bank.sounds.insert(key, Sound::Original(original));
            Ok(())
        })
    }
    /// Original Restore abandons the selected override and uses the common
    /// default sample, rather than restoring the source bank used at creation.
    pub fn restore_default_sound(&mut self, id: u64, index: usize) -> Result<(), String> {
        self.change(|library| {
            let bank = library
                .banks
                .iter_mut()
                .find(|b| b.id == id)
                .ok_or("Choose a bank first.")?;
            let phrase = bank.phrases.get(index).ok_or("Choose a phrase first.")?;
            let path = AssetPath::parse(&format!(
                "Data/Wav/{}/{}",
                phrase.kind.directory(),
                phrase.filename
            ))
            .string_err()?;
            bank.sounds.insert(
                (phrase.kind, phrase.filename.to_ascii_lowercase()),
                Sound::Original(path),
            );
            Ok(())
        })
    }
    pub fn undo(&mut self) -> bool {
        self.history.undo(&mut self.working)
    }
    pub fn cancel(&mut self) {
        self.working.clone_from(&self.saved);
        self.history.clear();
    }
    pub fn saved_snapshot(&mut self, library: BankLibrary) {
        self.saved = library;
        self.history.clear();
    }
}
