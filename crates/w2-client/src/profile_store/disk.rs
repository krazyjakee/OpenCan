use super::*;

#[derive(Clone, Debug)]
pub struct ProfileStore {
    content: ContentStore,
}
impl ProfileStore {
    pub fn new(directory: PathBuf) -> Result<Self, String> {
        let (magic, newest) = codec::NATIVE_HEADER;
        ContentStore::new(directory, Vec::new(), PROFILE_FILE, MAX_PROFILE_BYTES).map(|content| {
            Self {
                content: content.with_version_guard(magic, newest),
            }
        })
    }
    pub fn directory(&self) -> &Path {
        self.content.directory()
    }
    #[cfg(test)]
    pub fn path(&self) -> PathBuf {
        self.content.path()
    }
    pub fn load(&self) -> Result<Option<(UserProfile, bool)>, String> {
        self.content
            .load()?
            .map(|bytes| UserProfile::decode(&bytes))
            .transpose()
    }
    #[cfg(test)]
    pub fn save(&self, profile: &UserProfile) -> Result<(), String> {
        self.save_checked(profile, || Ok(()))
    }
    pub(crate) fn save_checked(
        &self,
        profile: &UserProfile,
        mut checkpoint: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        checkpoint()?;
        let bytes = profile.encode()?;
        let (magic, newest) = codec::NATIVE_HEADER;
        let content = ContentStore::new(
            self.directory().to_owned(),
            vec![profile.root()],
            PROFILE_FILE,
            MAX_PROFILE_BYTES,
        )?
        .with_version_guard(magic, newest);
        content.save_checked(&bytes, checkpoint)
    }
}
