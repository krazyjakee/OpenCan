//! Terrain domain jobs reuse the sole bounded source worker and cancellation.
use super::*;
use crate::StringErr;
use crate::terrain_generation::{
    GenerationJobRequest, TerrainImportRequest, prepare_generation, prepare_import,
};

impl SourceWorker {
    pub fn prepare_terrain_adoption(
        &mut self,
        source: Arc<NativeDirectory>,
        request: crate::terrain_generation::TerrainAdoptionRequest,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            let prepared =
                crate::terrain_generation::prepare_adoption(source.as_ref(), request, || {
                    context.checkpoint()
                })?;
            context.checkpoint()?;
            Ok(Inspection::TerrainPrepared(Box::new(prepared)))
        })
    }

    pub fn generate_terrain(
        &mut self,
        source: Arc<NativeDirectory>,
        request: GenerationJobRequest,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            let generated = prepare_generation(source.as_ref(), request, || context.checkpoint())?;
            context.checkpoint()?;
            Ok(Inspection::GeneratedTerrain(Box::new(generated)))
        })
    }

    pub fn import_terrain(
        &mut self,
        source: Arc<NativeDirectory>,
        request: TerrainImportRequest,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            let imported = prepare_import(source.as_ref(), request, || context.checkpoint())?;
            context.checkpoint()?;
            Ok(Inspection::TerrainImported(Box::new(imported)))
        })
    }

    /// User mono input lives outside originals; indexing and reads happen on
    /// the same worker, with the same limits and completion ownership.
    pub fn import_user_terrain(
        &mut self,
        root: PathBuf,
        request: TerrainImportRequest,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            context.checkpoint()?;
            let source = NativeDirectory::with_limits(root, source_limits()).string_err()?;
            context.checkpoint()?;
            let imported = prepare_import(&source, request, || context.checkpoint())?;
            context.checkpoint()?;
            Ok(Inspection::TerrainImported(Box::new(imported)))
        })
    }
}
