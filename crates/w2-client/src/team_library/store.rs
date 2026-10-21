//! Team codec adapter to the shared profile/content storage service.
use super::{TeamLibrary, codec::MAX_BYTES};
use crate::profile_store::ContentStore;
use std::path::PathBuf;

pub const FILE_NAME: &str = "teams-v1.w2lib";

#[derive(Clone, Debug)]
pub struct TeamStore {
    content: ContentStore,
}
impl TeamStore {
    pub fn new(directory: PathBuf, original_roots: Vec<PathBuf>) -> Result<Self, String> {
        let (magic, newest) = super::codec::NATIVE_HEADER;
        ContentStore::new(directory, original_roots, FILE_NAME, MAX_BYTES).map(|content| Self {
            content: content.with_version_guard(magic, newest),
        })
    }

    pub fn content(&self) -> &ContentStore {
        &self.content
    }
    pub fn load(&self) -> Result<Option<TeamLibrary>, String> {
        self.content
            .load()?
            .map(|bytes| TeamLibrary::decode(&bytes))
            .transpose()
    }
}
