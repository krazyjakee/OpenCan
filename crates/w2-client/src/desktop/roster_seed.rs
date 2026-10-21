//! Portable storage for the frontend's retained LogicSeed profile word.
use super::*;
use crate::preview_preferences::settings_file::{ReplaceError, exists, read_bounded, replace_file};
use std::io::Write;

const FILE_NAME: &str = "logic-seed-v1.bin";
const MAGIC: &[u8; 8] = b"W2SEED\x01\0";

pub(super) struct SeedProposal {
    pub seed: u32,
    next: u32,
    path: Option<PathBuf>,
}

fn regular(path: &Path) -> Result<bool, String> {
    exists(path, false).map_err(|error| match error {
        None => "The saved match seed must be a regular user file.".into(),
        Some(error) => format!("Could not inspect the saved match seed: {error}"),
    })
}

fn load(path: &Path) -> Result<Option<u32>, String> {
    if !regular(path)? {
        return Ok(None);
    }
    let bytes = std::fs::File::open(path)
        .and_then(|file| read_bounded(file, 12))
        .map_err(|error| format!("Could not read the saved match seed: {error}"))?;
    if bytes.len() != 12 || &bytes[..8] != MAGIC {
        return Err("The saved match seed has an invalid version or length.".into());
    }
    Ok(Some(u32::from_le_bytes(bytes[8..12].try_into().unwrap())))
}

fn save(path: &Path, word: u32) -> Result<(), String> {
    let directory = path.parent().ok_or("The match seed directory is absent.")?;
    if let Err(None) = exists(directory, true) {
        return Err("The match seed directory must be a regular user directory.".into());
    }
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Could not create the match seed directory: {error}"))?;
    regular(path)?;
    replace_file(
        path,
        |file| {
            file.write_all(MAGIC)?;
            file.write_all(&word.to_le_bytes())
        },
        || Ok::<(), std::convert::Infallible>(()),
        |from, to| std::fs::rename(from, to),
    )
    .map_err(|error| match error {
        ReplaceError::SlotsFull => "The match seed has no free temporary storage slot.".into(),
        ReplaceError::Io("create temporary file for", error) => {
            format!("Could not stage the match seed: {error}")
        }
        ReplaceError::Io(_, error) => format!("Could not retain the next match seed: {error}"),
        ReplaceError::Refused(never) => match never {},
    })
}

impl DesktopShell {
    pub(super) fn prepare_roster_seed(
        &self,
        draft: &w2_app::MatchDraft,
        continuation: bool,
    ) -> Result<Option<SeedProposal>, String> {
        if draft.seed.is_some() {
            return Ok(None);
        }
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "The system clock cannot resolve a new match seed.")?
            .as_secs() as u32;
        let path = self
            .walk_preferences
            .as_ref()
            .map(|store| {
                self.preview_storage_allowed(store)?;
                Ok::<_, String>(store.directory().join(FILE_NAME))
            })
            .transpose()?;
        let retained = match &path {
            Some(path) => load(path)?,
            None => self.roster_seed,
        };
        let mut proposal = w2_content::logic_seed::resolve(seconds, retained);
        if !continuation {
            //426f1b creates its seed before normal479683 requests the launch seed.
            proposal = w2_content::logic_seed::resolve(seconds, Some(proposal.next_profile));
        }
        Ok(Some(SeedProposal {
            seed: proposal.seed,
            next: proposal.next_profile,
            path,
        }))
    }

    pub(super) fn commit_roster_seed(&mut self, proposal: SeedProposal) -> Result<(), String> {
        if let Some(path) = &proposal.path {
            self.user_storage_allowed(path)?;
            save(path, proposal.next)?;
        }
        self.roster_seed = Some(proposal.next);
        Ok(())
    }
}
