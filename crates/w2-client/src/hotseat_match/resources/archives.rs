//! Transaction-local parsed archives. Byte equality protects explicit helper
//! calls whose source was replaced; ordinary Start already snapshots its reads.
use crate::StringErr;
use std::{collections::BTreeMap, sync::Arc};
use w2_assets::{AssetData, AssetPath};
use w2_formats::archive::{ArchiveError, OwnedDirectory};

const MAX_PARSED_BYTES: usize = 64 * 1024 * 1024;
const MAX_ARCHIVES: usize = 256;

type CheckedArchive = (Arc<[u8]>, Result<Arc<OwnedDirectory>, ArchiveError>);

#[derive(Clone, Default)]
pub(in crate::hotseat_match) struct Archives {
    entries: BTreeMap<String, CheckedArchive>,
    bytes: usize,
    pub(in crate::hotseat_match) parses: usize,
}

impl Archives {
    pub(in crate::hotseat_match) fn parse(
        &mut self,
        asset: &AssetData,
    ) -> Result<Arc<OwnedDirectory>, String> {
        let key = AssetPath::parse(&asset.info.path)
            .string_err()?
            .case_key()
            .to_owned();
        if let Some((bytes, result)) = self.entries.get(&key)
            && bytes.as_ref() == asset.bytes.as_slice()
        {
            return result.clone().string_err();
        }
        if self.entries.len() >= MAX_ARCHIVES
            || asset.bytes.len() > MAX_PARSED_BYTES.saturating_sub(self.bytes)
        {
            return Err("Parsed match archives exceed the bounded preparation cache.".into());
        }
        let bytes: Arc<[u8]> = Arc::from(asset.bytes.as_slice());
        self.parses += 1;
        let result = OwnedDirectory::parse(Arc::clone(&bytes)).map(Arc::new);
        let retained = result
            .as_ref()
            .map_or(bytes.len(), |directory| directory.retained_bytes());
        if retained > MAX_PARSED_BYTES.saturating_sub(self.bytes) {
            return Err("Parsed match archives exceed the bounded preparation cache.".into());
        }
        // Replacement is uncommon (only stand-alone mutable fixture helpers).
        // Keeping its previous charge is conservative and bounds all work.
        self.bytes += retained;
        self.entries.insert(key, (bytes, result.clone()));
        result.string_err()
    }

    pub(in crate::hotseat_match) fn release(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}
