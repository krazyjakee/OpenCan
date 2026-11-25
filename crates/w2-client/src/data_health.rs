//! Checks the original files a match needs, so a player learns which file is
//! missing or damaged instead of seeing a later, generic failure.

use crate::StringErr;
use crate::terrain_source::TerrainSource;
use sha2::{Digest, Sha256};
use w2_assets::{AssetError, AssetSource};
use w2_formats::archive::Directory;
use w2_formats::weapon_scheme::OwnedWeaponScheme;

pub(crate) const GRAPHICS: &str = "Data/Gfx/Gfx.dir";
pub(crate) const LANDSCAPE: &str = "Data/land.dat";
pub(crate) const WEAPONS: &str = "Weapons/Worms.wep";
pub(crate) const REQUIRED_FILES: [&str; 3] = [GRAPHICS, LANDSCAPE, WEAPONS];

/// `Data/Gfx/Gfx.dir` of the English GOG release, the only tested edition.
/// The landscape and weapon files are rewritten by the original game, so only
/// the graphics archive identifies an edition.
const REFERENCE_GRAPHICS_SHA256: &str =
    "93104096809139b714becee083e03922be0ad5455ae7f0046b455b23f49e9eef";

type Parse = fn(&[u8]) -> Result<(), String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileProblem {
    Missing,
    Unreadable(String),
    Damaged(String),
}

impl FileProblem {
    pub(crate) fn short_label(&self) -> &'static str {
        match self {
            Self::Missing => "Missing",
            Self::Unreadable(_) => "Unreadable",
            Self::Damaged(_) => "Damaged",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataHealth {
    pub problems: Vec<(&'static str, FileProblem)>,
    /// False when the graphics archive reads but differs from the tested edition.
    pub recognised_edition: bool,
}

pub(crate) fn check(source: &dyn AssetSource) -> DataHealth {
    let mut problems = Vec::new();
    let mut recognised_edition = true;
    let checks: [(&'static str, Parse); 3] = [
        (GRAPHICS, |bytes| {
            Directory::parse(bytes).map(drop).string_err()
        }),
        (LANDSCAPE, |bytes| {
            TerrainSource::parse(bytes).map(drop).string_err()
        }),
        (WEAPONS, |bytes| {
            OwnedWeaponScheme::parse(bytes).map(drop).string_err()
        }),
    ];
    for (path, parse) in checks {
        let bytes = match source.read(path) {
            Ok(data) => data.bytes,
            Err(AssetError::Missing { .. }) => {
                problems.push((path, FileProblem::Missing));
                continue;
            }
            Err(error) => {
                problems.push((path, FileProblem::Unreadable(error.to_string())));
                continue;
            }
        };
        if let Err(reason) = parse(&bytes) {
            problems.push((path, FileProblem::Damaged(reason)));
        } else if path == GRAPHICS {
            recognised_edition =
                format!("{:x}", Sha256::digest(&bytes)) == REFERENCE_GRAPHICS_SHA256;
        }
    }
    DataHealth {
        problems,
        recognised_edition,
    }
}

impl DataHealth {
    pub(crate) fn has_problems(&self) -> bool {
        !self.problems.is_empty()
    }

    pub(crate) fn problem_for(&self, path: &str) -> Option<&FileProblem> {
        self.problems
            .iter()
            .find(|(candidate, _)| *candidate == path)
            .map(|(_, problem)| problem)
    }

    pub(crate) fn checklist(&self) -> [(&'static str, Option<&FileProblem>); 3] {
        REQUIRED_FILES.map(|path| (path, self.problem_for(path)))
    }

    pub(crate) fn summary(&self) -> String {
        if self.problems.is_empty() {
            return if self.recognised_edition {
                "All required game files are present and readable.".to_owned()
            } else {
                format!(
                    "All required game files are readable, but {GRAPHICS} differs from the tested English GOG release, so some content may not display correctly."
                )
            };
        }
        let mut parts = Vec::new();
        for (path, problem) in &self.problems {
            parts.push(match problem {
                FileProblem::Missing => format!("{path} is missing"),
                FileProblem::Unreadable(reason) => format!("{path} cannot be read ({reason})"),
                FileProblem::Damaged(reason) => format!("{path} is damaged ({reason})"),
            });
        }
        format!(
            "{}. Replace these files from your original installation.",
            parts.join("; ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_maps_required_files_to_ok_or_problem_labels() {
        let health = DataHealth {
            problems: vec![
                (LANDSCAPE, FileProblem::Missing),
                (WEAPONS, FileProblem::Damaged("truncated".to_owned())),
            ],
            recognised_edition: true,
        };
        assert!(health.has_problems());
        let rows: Vec<(&str, &str)> = health
            .checklist()
            .into_iter()
            .map(|(path, problem)| (path, problem.map_or("OK", FileProblem::short_label)))
            .collect();
        assert_eq!(
            rows,
            vec![
                (GRAPHICS, "OK"),
                (LANDSCAPE, "Missing"),
                (WEAPONS, "Damaged"),
            ]
        );
        assert_eq!(
            FileProblem::Unreadable("io".to_owned()).short_label(),
            "Unreadable"
        );
    }
}
