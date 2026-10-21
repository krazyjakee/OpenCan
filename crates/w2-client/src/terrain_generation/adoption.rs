//! Full scene/resource preparation for the existing worker's Apply operation.
use super::*;
use crate::StringErr;
use crate::hotseat_match::{MatchResourceSelection, PreparedMatchResources};
use std::cell::RefCell;
use w2_assets::{AssetData, AssetError};

#[derive(Clone)]
pub struct TerrainAdoptionRequest {
    pub owner_revision: u64,
    pub landscape: Arc<[u8]>,
    pub selection: MatchResourceSelection,
}
impl std::fmt::Debug for TerrainAdoptionRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerrainAdoptionRequest")
            .field("owner_revision", &self.owner_revision)
            .field("landscape_bytes", &self.landscape.len())
            .field("selection", &self.selection)
            .finish()
    }
}
pub struct PreparedTerrainAdoption {
    pub request: TerrainAdoptionRequest,
    pub resources: PreparedMatchResources,
}
impl std::fmt::Debug for PreparedTerrainAdoption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedTerrainAdoption")
            .field("request", &self.request)
            .field("identity", &self.resources.identity)
            .finish_non_exhaustive()
    }
}

struct CheckedSource<'a, F> {
    source: &'a dyn AssetSource,
    checkpoint: RefCell<&'a mut F>,
}
impl<F: FnMut() -> Result<(), String>> CheckedSource<'_, F> {
    fn checkpoint(&self, path: &str) -> Result<(), AssetError> {
        (self.checkpoint.borrow_mut())().map_err(|message| AssetError::Io {
            path: path.to_owned(),
            kind: std::io::ErrorKind::Interrupted,
            message,
        })
    }
}
impl<F: FnMut() -> Result<(), String>> AssetSource for CheckedSource<'_, F> {
    fn read(&self, path: &str) -> Result<AssetData, AssetError> {
        self.checkpoint(path)?;
        let asset = self.source.read(path)?;
        self.checkpoint(path)?;
        Ok(asset)
    }
}

pub fn prepare_adoption(
    source: &dyn AssetSource,
    request: TerrainAdoptionRequest,
    mut checkpoint: impl FnMut() -> Result<(), String>,
) -> Result<PreparedTerrainAdoption, String> {
    if request.landscape.len() > crate::source::SHELL_READ_BYTES {
        return Err("Terrain adoption exceeds the bounded landscape limit.".to_owned());
    }
    for path in [
        &request.selection.landscape_path,
        &request.selection.sprite_archive_path,
    ] {
        w2_assets::AssetPath::parse(path).string_err()?;
    }
    checkpoint()?;
    let resources = {
        let checked = CheckedSource {
            source,
            checkpoint: RefCell::new(&mut checkpoint),
        };
        PreparedMatchResources::prepare_with_landscape(
            &checked,
            &request.selection,
            &request.landscape,
        )?
    };
    checkpoint()?;
    Ok(PreparedTerrainAdoption { request, resources })
}
