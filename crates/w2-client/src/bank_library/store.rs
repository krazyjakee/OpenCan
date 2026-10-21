//! Native codec adapter. The shared ContentStore owns every filesystem write.
#[cfg(test)]
use super::BankLibrary;
use super::{FILE_NAME, MAX_LIBRARY_BYTES};
use crate::profile_store::ContentStore;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct BankStore {
    content: ContentStore,
}
impl BankStore {
    pub fn new(directory: PathBuf, original_roots: Vec<PathBuf>) -> Result<Self, String> {
        let (magic, newest) = super::codec::NATIVE_HEADER;
        ContentStore::new(directory, original_roots, FILE_NAME, MAX_LIBRARY_BYTES).map(|content| {
            Self {
                content: content.with_version_guard(magic, newest),
            }
        })
    }
    pub fn content(&self) -> &ContentStore {
        &self.content
    }
    #[cfg(test)]
    pub fn load(&self) -> Result<Option<BankLibrary>, String> {
        self.content
            .load()?
            .map(|b| BankLibrary::from_bytes(&b))
            .transpose()
    }
    #[cfg(test)]
    pub fn save(&self, library: &BankLibrary) -> Result<(), String> {
        self.content.save(&library.to_bytes()?)
    }
    #[cfg(test)]
    pub(super) fn save_checked(
        &self,
        library: &BankLibrary,
        checkpoint: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        self.content.save_checked(&library.to_bytes()?, checkpoint)
    }
}
