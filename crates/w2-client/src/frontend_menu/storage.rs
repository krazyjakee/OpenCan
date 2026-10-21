use super::*;
use crate::profile_store::ContentStore;
use w2_assets::{AssetError, AssetSource};

/// Called on the existing bounded source worker. Only selected artwork/default
/// scheme data is cached; executable code and imports never enter the bundle.
pub(crate) fn load(
    source: &dyn AssetSource,
    cache: Option<&ContentStore>,
    checkpoint: impl Fn() -> Result<(), String>,
) -> Result<(MenuAssets, String), String> {
    checkpoint()?;
    match source.read(DATA_BUNDLE_PATH) {
        Ok(data) => {
            let assets = MenuAssets::from_bundle(&data.bytes)?;
            assets.validate_samples(&checkpoint)?;
            return Ok((
                assets,
                "Original menu artwork loaded from data-only resources.".to_owned(),
            ));
        }
        Err(AssetError::Missing { .. }) => {}
        Err(error) => return Err(error.to_string()),
    }
    let mut notice = String::new();
    let mut previous = None;
    if let Some(cache) = cache {
        match cache.load().and_then(|bytes| {
            bytes
                .map(|bytes| {
                    let assets = MenuAssets::from_bundle(&bytes)?;
                    assets.validate_samples(&checkpoint)?;
                    Ok(assets)
                })
                .transpose()
        }) {
            Ok(Some(assets))
                if assets.images.len() == IMAGES.len()
                    && assets.weapon_defaults.is_some()
                    && SAMPLE_IDS.iter().all(|id| assets.samples.contains_key(id))
                    && assets.samples.contains_key(&322)
                    && assets.strings.as_ref().is_some_and(|strings| {
                        [17, 119, 140, 141, 600, 743, 744, 2028, 2133, 3500, 3512]
                            .iter()
                            .all(|id| strings.contains_key(id))
                    })
                    && assets.readout_units.is_some()
                    && assets.templates.as_ref().is_some_and(|templates| {
                        super::templates::MISSION_DIALOGS
                            .iter()
                            .chain(super::templates::LAYOUT_DIALOGS.iter())
                            .chain(super::templates::TERRAIN_DIALOGS.iter())
                            .chain(super::templates::SETUP_TEAM_DIALOGS.iter())
                            .all(|id| templates.contains_key(id))
                    })
                    && assets.mission_failure_background.is_some()
                    && assets.mission_start_faces.is_some()
                    && assets.credits_background.is_some()
                    && assets.statistics_background.is_some()
                    && assets.results_illustrations.is_some()
                    && assets.editor_icons.is_some()
                    && assets.multiplayer_art.is_some()
                    && assets.terrain_reserved_code.is_some()
                    && assets.random_names.is_some()
                    && assets.video_previews.is_some()
                    && assets.cd_titles.is_some() =>
            {
                return Ok((
                    assets,
                    "Original frontend resources loaded from your local data-only import."
                        .to_owned(),
                ));
            }
            Ok(Some(assets)) => previous = Some(assets),
            Ok(None) => {}
            Err(error) => notice = format!("Previous artwork import could not be read: {error} "),
        }
    }
    checkpoint()?;
    let imported = source.read("frontend.exe").map_err(|error| {
        format!("Original menu artwork is unavailable: {error}. Import artwork from your original installation or supply {DATA_BUNDLE_PATH}. Play and Settings remain available.")
    }).and_then(|original| MenuAssets::bundle_from_pe(&original.bytes)).and_then(|bundle| {
        let assets = MenuAssets::from_bundle(&bundle)?;
        assets.validate_samples(&checkpoint)?;
        Ok((bundle, assets))
    });
    let (bundle, assets) = match imported {
        Ok(imported) => imported,
        Err(error) => {
            // Cancellation must remain a cancellation, even when an older
            // import could otherwise supply usable data for this run.
            checkpoint()?;
            if let Some(assets) = previous {
                return Ok((
                    assets,
                    format!(
                        "Existing data-only frontend import retained. Newer setup/default/sample resources could not be imported: {error}"
                    ),
                ));
            }
            return Err(error);
        }
    };
    checkpoint()?;
    match cache {
        Some(cache) => match cache.save_checked(&bundle, &checkpoint) {
            Ok(()) => notice.push_str("Original menu artwork imported. Future starts can use the data-only import without frontend.exe."),
            Err(error) => notice.push_str(&format!("Artwork is available for this run; local import could not be saved: {error}")),
        },
        None => notice.push_str("Original menu artwork loaded for this run. User storage is unavailable; a data-only artwork bundle can be supplied separately."),
    }
    Ok((assets, notice))
}
