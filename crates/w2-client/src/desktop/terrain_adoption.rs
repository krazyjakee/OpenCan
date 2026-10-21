//! Shared normal-factory adoption; editor/generation children own draft work.
use super::*;
use crate::StringErr;
use crate::hotseat_match::{MatchResourceSelection, NormalHotseatFactory};
use crate::terrain_generation::{PreparedTerrainAdoption, TerrainAdoptionRequest};

impl DesktopShell {
    /// Complete checked LND bytes become the actual Setup terrain transaction
    /// and the immutable source for normal Start/rematch. No scratch resource,
    /// alternate match loop or direct simulation mutation is introduced.
    pub fn begin_terrain_adoption(
        &mut self,
        owner_revision: u64,
        landscape: Arc<[u8]>,
    ) -> Result<(), String> {
        if !(self.shell.view() == View::Editor(EditorKind::Terrain)
            || self.terrain_setup_regeneration_active())
            || self.worker.busy()
            || self.has_active_hotseat()
        {
            return Err(
                "Finish loading and open the Setup terrain editor before applying.".to_owned(),
            );
        }
        let selection = MatchResourceSelection {
            landscape_path: "UserTerrain/Selected.lnd".to_owned(),
            sprite_archive_path: self.scene_sprite_archive_path.clone(),
        };
        let source = Arc::clone(
            self.source
                .as_ref()
                .ok_or("Choose your original game-data folder first.")?,
        );
        self.worker.prepare_terrain_adoption(
            source,
            TerrainAdoptionRequest {
                owner_revision,
                landscape,
                selection,
            },
        )?;
        self.worker.bind_owner(self.job_owner_stamp());
        Ok(())
    }

    /// The guarded terrain child validates the pending editor revision before
    /// calling this commit. All resource/scene decoding completed on the worker.
    pub fn finish_terrain_adoption(
        &mut self,
        ctx: &ui::Context,
        prepared: PreparedTerrainAdoption,
    ) -> Result<(), String> {
        let from_setup = self.terrain_setup_regeneration_active();
        if !(self.shell.view() == View::Editor(EditorKind::Terrain) || from_setup)
            || self.worker.busy()
            || self.has_active_hotseat()
            || self.source.is_none()
        {
            return Err(
                "Open the idle Setup terrain editor before accepting prepared terrain.".to_owned(),
            );
        }
        if prepared.request.selection.landscape_path != "UserTerrain/Selected.lnd"
            || prepared.request.selection.sprite_archive_path != self.scene_sprite_archive_path
        {
            return Err("Terrain resource selection changed during preparation. Previous selection retained.".to_owned());
        }
        let PreparedTerrainAdoption { request, resources } = prepared;
        let image = resources.scene.image();
        let atlas = resources.scene.atlas().image();
        let max_side = ctx.input(|input| input.max_texture_side);
        if [image.width, image.height, atlas.width, atlas.height]
            .iter()
            .any(|side| usize::from(*side) > max_side)
        {
            return Err(format!(
                "Terrain exceeds this display's {max_side}-pixel texture limit. Previous selection retained."
            ));
        }
        // The worker prepares an exclusive scene for the mutable preview.
        // Check ownership before committing any setup or factory changes.
        let scene = Arc::try_unwrap(resources.scene).map_err(|_| {
            "The prepared terrain preview is still shared. Previous selection retained.".to_owned()
        })?;
        let mut shell = self.shell.clone();
        if from_setup {
            shell.open_editor(EditorKind::Terrain).string_err()?;
        }
        shell.apply_terrain_edits()?;
        let factory = Box::new(NormalHotseatFactory::with_selected_landscape(
            request.selection.landscape_path.clone(),
            request.landscape,
        ));
        self.install_hotseat_factory(factory)?;
        self.shell = shell;
        self.scene_landscape_path = request.selection.landscape_path;
        self.scene_loaded_landscape = AssetPath::parse(&self.scene_landscape_path).ok();
        self.scene_anchor = scene.anchor();
        self.scene = Some(Box::new(scene));
        self.scene_summary = "User terrain selected for the next match and rematches.".to_owned();
        self.scene_sources_open = false;
        self.update_scene_texture(ctx, true);
        self.data_message = "Terrain applied. Other setup choices retained.".to_owned();
        Ok(())
    }

    /// Called only after successful original Scene acceptance, never on failed
    /// load/cancel. It releases a previous generated source for later Start.
    pub(super) fn select_original_hotseat_terrain(&mut self) {
        self.restore_original_hotseat_terrain_factory();
    }
}
