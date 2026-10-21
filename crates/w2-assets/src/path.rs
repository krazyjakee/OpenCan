//! Conservative Windows-style relative paths; no filesystem access.
//! Non-ASCII names use the explicit Windows-1252 repertoire. No locale-dependent
//! normalization or replacement byte can change a retained resource identity.

use crate::{AssetError, hint};

pub const MAX_PATH_BYTES: usize = 4096;
pub const MAX_COMPONENT_BYTES: usize = 255;
pub const MAX_COMPONENTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathProblem {
    Empty,
    Absolute,
    TooLong,
    TooDeep,
    UnsupportedEncoding,
    EmptyComponent,
    Traversal,
    InvalidWindowsCharacter,
    TrailingWindowsAlias,
    ReservedWindowsName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetPath {
    retained: String,
    folded: String,
}

impl AssetPath {
    pub fn parse(path: &str) -> Result<Self, AssetError> {
        let fail = |problem| AssetError::InvalidPath {
            path: hint(path),
            problem,
        };
        if path.is_empty() {
            return Err(fail(PathProblem::Empty));
        }
        if path.len() > MAX_PATH_BYTES {
            return Err(fail(PathProblem::TooLong));
        }
        if w2_formats::legacy_text::encode_windows1252(path).is_err() {
            return Err(fail(PathProblem::UnsupportedEncoding));
        }
        if path.starts_with('/') || path.starts_with('\\') {
            return Err(fail(PathProblem::Absolute));
        }
        let retained = path.replace('\\', "/");
        for (index, component) in retained.split('/').enumerate() {
            if index >= MAX_COMPONENTS {
                return Err(fail(PathProblem::TooDeep));
            }
            if component.is_empty() {
                return Err(fail(PathProblem::EmptyComponent));
            }
            if component == "." || component == ".." {
                return Err(fail(PathProblem::Traversal));
            }
            if component.len() > MAX_COMPONENT_BYTES {
                return Err(fail(PathProblem::TooLong));
            }
            if component
                .chars()
                .any(|character| character.is_control() || "<>:\"|?*".contains(character))
            {
                return Err(fail(PathProblem::InvalidWindowsCharacter));
            }
            if component.ends_with('.') || component.ends_with(' ') {
                return Err(fail(PathProblem::TrailingWindowsAlias));
            }
            let stem = component
                .split('.')
                .next()
                .unwrap_or(component)
                .trim_end_matches(' ');
            let folded_stem = stem.to_lowercase();
            let device_number = folded_stem
                .strip_prefix("com")
                .or_else(|| folded_stem.strip_prefix("lpt"));
            let reserved = ["con", "prn", "aux", "nul"]
                .iter()
                .any(|word| stem.eq_ignore_ascii_case(word))
                || matches!(
                    device_number,
                    Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
                );
            if reserved {
                return Err(fail(PathProblem::ReservedWindowsName));
            }
        }
        // Every admitted uppercase character has a single Windows-1252
        // lowercase scalar. No language choice or Unicode normalization runs.
        let folded = retained.to_lowercase();
        Ok(Self { retained, folded })
    }

    pub fn as_str(&self) -> &str {
        &self.retained
    }

    pub fn case_key(&self) -> &str {
        &self.folded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_names_and_folds_ascii_with_windows_separators() {
        let path = AssetPath::parse("Data\\LEVEL\\Art\\LEVEL.DIR").unwrap();
        assert_eq!(path.as_str(), "Data/LEVEL/Art/LEVEL.DIR");
        assert_eq!(path.case_key(), "data/level/art/level.dir");
    }

    #[test]
    fn rejects_traversal_windows_aliases_and_unsupported_encodings() {
        for path in [
            "",
            "/Data/file",
            "\\Data\\file",
            "C:\\Data\\file",
            "Data/../file",
            "Data/./file",
            "Data//file",
            "Data/file/",
            "Data/file.",
            "Data/file ",
            "Data/NUL.txt",
            "Data/CON .txt",
            "Data/COM9.wav",
            "Data/file:stream",
            "Data/file\0",
            "Data/漢.wav",
            "Data/e\u{0301}.wav",
            "Data/COM¹.wav",
            "Data/lpt².txt",
        ] {
            assert!(
                matches!(AssetPath::parse(path), Err(AssetError::InvalidPath { .. })),
                "{path:?}"
            );
        }
    }

    #[test]
    fn supported_legacy_names_keep_exact_spelling_and_locale_independent_case_keys() {
        let path = AssetPath::parse("Data\\Wav\\Speech\\FRANÇAIS\\Été.wav").unwrap();
        assert_eq!(path.as_str(), "Data/Wav/Speech/FRANÇAIS/Été.wav");
        assert_eq!(path.case_key(), "data/wav/speech/français/été.wav");
        assert_eq!(AssetPath::parse("aBé").unwrap().as_str(), "aBé");
        assert_eq!(
            AssetPath::parse("Straße/Œuvre").unwrap().case_key(),
            "straße/œuvre"
        );
        for path in [
            "Français/../x",
            "Français/NUL.wav",
            "Français/x:stream",
            "Français\0x",
            "Français/x ",
        ] {
            assert!(AssetPath::parse(path).is_err(), "{path:?}");
        }
    }

    #[test]
    fn bounds_path_depth_and_error_context() {
        let deep = vec!["a"; MAX_COMPONENTS + 1].join("/");
        assert!(matches!(
            AssetPath::parse(&deep),
            Err(AssetError::InvalidPath {
                problem: PathProblem::TooDeep,
                ..
            })
        ));
        let long = "x".repeat(MAX_PATH_BYTES + 1);
        let Err(AssetError::InvalidPath { path, problem }) = AssetPath::parse(&long) else {
            panic!("expected bounded path error")
        };
        assert_eq!(problem, PathProblem::TooLong);
        assert!(path.len() <= 160);
    }
}
