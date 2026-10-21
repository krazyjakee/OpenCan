//! Immutable identities for retained scene and resource-preview decoders.
//!
//! Digests are caller-supplied SHA256 values; these types neither compute nor
//! verify them. Resolved archive names use ASCII case folding only. Slash and
//! backslash remain distinct, matching Directory lookup; these are not file paths.
//! This proves no entry existence, filesystem containment or landscape-slot
//! validity. The decoder contract revision is application-owned, not a native
//! resource version. There is no filesystem access or cache framework here.

/// Current retained decoder contract. Bump when decoding semantics change so
/// previously prepared resources cannot compare equal under changed decoding.
pub const DECODER_REVISION: u32 = 1;

use std::hash::{Hash, Hasher};
use w2_formats::archive::{ArchiveError, is_supported_entry_name};

fn checked_entry(name: &str) -> Result<String, ArchiveError> {
    if name.len() > w2_formats::archive::MAX_NAME_BYTES {
        return Err(ArchiveError::InvalidName(0));
    }
    let folded = name.to_ascii_lowercase();
    if is_supported_entry_name(&folded) {
        Ok(folded)
    } else {
        Err(ArchiveError::InvalidName(0))
    }
}

/// Owned content/decoder identity; revision semantics are explicitly caller-owned.
/// Equality follows Directory's ASCII case folding and preserves separator bytes.
#[derive(Clone, Debug)]
pub struct SceneResourceIdentity {
    landscape_digest: [u8; 32],
    sprite_archive_digest: [u8; 32],
    selected_entry: String,
    decoder_revision: u32,
}

impl SceneResourceIdentity {
    pub(crate) fn from_digests(
        landscape_digest: [u8; 32],
        sprite_archive_digest: [u8; 32],
        selected_entry: &str,
        decoder_revision: u32,
    ) -> Result<Self, ArchiveError> {
        let selected_entry = checked_entry(selected_entry)?;
        Ok(Self {
            landscape_digest,
            sprite_archive_digest,
            selected_entry,
            decoder_revision,
        })
    }

    pub fn landscape_digest(&self) -> &[u8; 32] {
        &self.landscape_digest
    }
    pub fn sprite_archive_digest(&self) -> &[u8; 32] {
        &self.sprite_archive_digest
    }
    pub fn selected_entry(&self) -> &str {
        &self.selected_entry
    }
    pub fn decoder_revision(&self) -> u32 {
        self.decoder_revision
    }
}

impl PartialEq for SceneResourceIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.landscape_digest == other.landscape_digest
            && self.sprite_archive_digest == other.sprite_archive_digest
            && self.decoder_revision == other.decoder_revision
            && self.selected_entry == other.selected_entry
    }
}

impl Hash for SceneResourceIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.landscape_digest.hash(state);
        self.sprite_archive_digest.hash(state);
        self.decoder_revision.hash(state);
        self.selected_entry.hash(state);
    }
}

/// Content, selection and decoder identity for one retained resource preview.
#[derive(Clone, Debug)]
pub struct PreviewResourceIdentity {
    source_digest: [u8; 32],
    selected_entry: Option<String>,
    landscape_slot: usize,
    decoder_revision: u32,
}

impl PreviewResourceIdentity {
    pub(crate) fn from_digest(
        source_digest: [u8; 32],
        selected_entry: Option<&str>,
        landscape_slot: usize,
        decoder_revision: u32,
    ) -> Result<Self, ArchiveError> {
        let selected_entry = selected_entry.map(checked_entry).transpose()?;
        Ok(Self {
            source_digest,
            selected_entry,
            landscape_slot,
            decoder_revision,
        })
    }
}

impl PartialEq for PreviewResourceIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.source_digest == other.source_digest
            && self.landscape_slot == other.landscape_slot
            && self.decoder_revision == other.decoder_revision
            && self.selected_entry == other.selected_entry
    }
}

impl Hash for PreviewResourceIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.source_digest.hash(state);
        self.landscape_slot.hash(state);
        self.decoder_revision.hash(state);
        self.selected_entry.hash(state);
    }
}

impl Eq for SceneResourceIdentity {}
impl Eq for PreviewResourceIdentity {}
