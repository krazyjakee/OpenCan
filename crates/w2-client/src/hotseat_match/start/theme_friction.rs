//! Resolve the existing GAME friction byte from the same prepared landscape.
//! No draft/projection mutation, second LND read, tick IO or physics conversion.
use crate::StringErr;
use crate::shell::Shell;
use w2_assets::{AssetError, AssetPath, AssetSource};
use w2_formats::theme_sidecar::{MAX_THEME_SIDECAR_BYTES, missing_friction, parse_friction};

pub(super) fn resolve(
    setup: &Shell,
    source: &dyn AssetSource,
    level_archive: Result<Option<&AssetPath>, String>,
) -> Result<u8, String> {
    let retained = setup
        .option_projection()
        .ok_or("Select an option scheme before starting.")?;
    let rules = setup
        .imported_options()
        .ok_or("Select an option scheme before starting.")?
        .validated()
        .string_err()?;
    //42be98..42beae bypasses both terrain services for nonzero selections.
    //Reuse the already checked projection; do not duplicate its numeric ladder.
    if rules.friction_selection() != 0 {
        return Ok(retained.projection().friction_byte());
    }
    //Default is resolved again at Start, including restored/imported GAME.
    //42be88 ->445901 adjusts this+194; 45c8e4 forwards selected+3c to
    //the same448875 reader with no arithmetic on its returned value. Neither
    //Default branch tests imported provenance or gives GAME a9c precedence
    //over a selected theme. Keep that retained source immutable for restoration.
    let Some(level_archive) = level_archive? else {
        //No selected theme directory: retain the explicitly initialized source,
        //matching42be65's absent direct provider branch. This is not a default
        //for a named theme with an unavailable/corrupt sidecar.
        return Ok(retained.default_friction_byte());
    };
    let path = sidecar_path(level_archive)?;
    let data = match source.read(path.as_str()) {
        Ok(data) => data,
        Err(AssetError::Missing { .. }) => return Ok(missing_friction().raw as u8),
        Err(error) => {
            return Err(format!(
                "Selected terrain friction {}: {error}",
                path.as_str()
            ));
        }
    };
    //AssetSource bounds the actual read. The consumer's smaller sidecar cap is
    //checked before parsing, and the returned descriptor cannot name a different
    //record or claim a different extent. Security/source-change errors remain
    //diagnostic; they are not confused with the original fopen-missing result.
    if data.bytes.len() > MAX_THEME_SIDECAR_BYTES
        || data.info.bytes > MAX_THEME_SIDECAR_BYTES as u64
    {
        return Err(format!(
            "Selected terrain friction {} exceeds the {MAX_THEME_SIDECAR_BYTES}-byte sidecar limit.",
            path.as_str()
        ));
    }
    let actual = AssetPath::parse(&data.info.path).string_err()?;
    if actual.case_key() != path.case_key() || data.info.bytes != data.bytes.len() as u64 {
        return Err(format!(
            "Selected terrain friction {} changed during preparation.",
            path.as_str()
        ));
    }
    let value = parse_friction(&data.bytes)
        .map_err(|error| format!("Selected terrain friction {}: {error}", path.as_str()))?;
    //The original42be75 stores AL, not a clamped percent or signed coefficient.
    //The accepted movement/ballistic owners consume this existing GAME byte.
    Ok(value.raw as u8)
}

fn sidecar_path(level_archive: &AssetPath) -> Result<AssetPath, String> {
    let (directory, filename) = level_archive
        .as_str()
        .rsplit_once('/')
        .ok_or("Selected terrain archive has no theme directory.")?;
    if !filename.eq_ignore_ascii_case("Level.dir") {
        return Err("Selected terrain archive is not a Level.dir resource.".to_owned());
    }
    AssetPath::parse(&format!("{directory}/FRICTION.TXT")).string_err()
}
