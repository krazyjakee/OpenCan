//! 488cf1/488ee0/488f6d resource chooser colour metadata. The external text
//! remains data; no original palette or undefined missing-file colour is built in.
use super::*;
use w2_assets::{AssetPath, AssetSource, NativeDirectory};

impl MenuAssets {
    /// Called by the existing source worker after either bundle or PE import.
    /// At most 128 metadata reads of 4096 bytes; no archive pixels are decoded.
    pub(crate) fn load_terrain_colours(
        &mut self,
        source: &NativeDirectory,
        checkpoint: impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        self.terrain_colours.clear();
        let mut directories: Vec<_> = source
            .files()
            .filter_map(|file| {
                let (directory, name) = file.path.rsplit_once('/')?;
                let name = AssetPath::parse(name).ok()?;
                matches!(name.case_key(), "level.dir" | "water.dir")
                    .then(|| AssetPath::parse(directory).ok())
                    .flatten()
            })
            .take(128)
            .collect();
        directories.sort_by(|a, b| a.case_key().cmp(b.case_key()));
        directories.dedup_by(|a, b| a.case_key() == b.case_key());
        for directory in directories {
            checkpoint()?;
            let path = format!("{}/colour.txt", directory.as_str());
            //NativeDirectory resolves the same checked Windows-1252 case key
            //as the chooser. Retain its actual indexed spelling for the read.
            let Ok(info) = source.info(&path) else {
                continue;
            };
            if info.bytes > w2_formats::theme_sidecar::MAX_THEME_SIDECAR_BYTES as u64 {
                continue;
            }
            let Ok(data) = source.read(&info.path) else {
                continue;
            };
            if let Ok(colour) = w2_formats::theme_sidecar::parse_water_colour(&data.bytes) {
                self.terrain_colours
                    .insert(directory.case_key().to_owned(), colour.rgb);
            }
        }
        checkpoint()
    }
}
