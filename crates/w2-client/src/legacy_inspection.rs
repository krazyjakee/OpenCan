//! Bounded owned metadata/compatibility bytes for explicitly selected legacy files.

use crate::StringErr;
use crate::team_import::{GameTeamSummary, selected_game_teams};
use w2_formats::internet_directory::InternetDirectory;
use w2_formats::legacy_session::{LegacyEventBlocks, LegacySession};
use w2_formats::legacy_stats::LegacyStats;

pub const MAX_LEGACY_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_INSPECTION_BLOCKS: usize = 4096;
pub const MAX_INSPECTION_BLOCK_BYTES: u32 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyFileKind {
    Session,
    Statistics,
    InternetDirectory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockInspection {
    Complete {
        blocks: usize,
        payload_bytes: usize,
    },
    Diagnostic {
        complete_blocks: usize,
        offset: usize,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyMetadata {
    Session {
        seed: u32,
        mode: i8,
        stream_bytes: usize,
        blocks: BlockInspection,
        teams: Result<Vec<GameTeamSummary>, String>,
    },
    Statistics {
        bytes: usize,
    },
    InternetDirectory {
        records: usize,
    },
}

/// Compatibility bytes never reference the source allocation or follow paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyInspection {
    bytes: Vec<u8>,
    metadata: LegacyMetadata,
}

impl LegacyInspection {
    pub fn from_bytes(kind: LegacyFileKind, bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_LEGACY_BYTES {
            return Err(format!(
                "Legacy file exceeds the {MAX_LEGACY_BYTES}-byte inspection limit"
            ));
        }
        let metadata = match kind {
            LegacyFileKind::Session => {
                let session = LegacySession::parse(bytes).string_err()?;
                let mut reader =
                    LegacyEventBlocks::new(session.event_bytes(), MAX_INSPECTION_BLOCK_BYTES);
                let mut blocks = 0;
                let mut payload_bytes = 0;
                let status = loop {
                    if reader.remaining() == 0 {
                        break BlockInspection::Complete {
                            blocks,
                            payload_bytes,
                        };
                    }
                    if blocks == MAX_INSPECTION_BLOCKS {
                        break BlockInspection::Diagnostic {
                            complete_blocks: blocks,
                            offset: reader.position(),
                            message: "Legacy stream inspection reached its block budget".to_owned(),
                        };
                    }
                    match reader.next_block() {
                        Ok(Some(payload)) => {
                            blocks += 1;
                            payload_bytes += payload.len();
                        }
                        Ok(None) => {
                            break BlockInspection::Complete {
                                blocks,
                                payload_bytes,
                            };
                        }
                        Err(error) => {
                            break BlockInspection::Diagnostic {
                                complete_blocks: blocks,
                                offset: reader.position(),
                                message: error.to_string(),
                            };
                        }
                    }
                };
                let configuration = session.configuration();
                let teams = selected_game_teams(&configuration);
                LegacyMetadata::Session {
                    seed: configuration.seed_word(),
                    mode: session.mode_raw(),
                    stream_bytes: session.event_bytes().len(),
                    blocks: status,
                    teams,
                }
            }
            LegacyFileKind::Statistics => {
                let stats = LegacyStats::parse(bytes).string_err()?;
                LegacyMetadata::Statistics {
                    bytes: stats.raw_bytes().len(),
                }
            }
            LegacyFileKind::InternetDirectory => {
                let directory = InternetDirectory::parse(bytes).string_err()?;
                LegacyMetadata::InternetDirectory {
                    records: directory.len(),
                }
            }
        };
        let mut retained = Vec::new();
        retained
            .try_reserve_exact(bytes.len())
            .map_err(|_| "Could not retain legacy compatibility bytes".to_owned())?;
        retained.extend_from_slice(bytes);
        Ok(Self {
            bytes: retained,
            metadata,
        })
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn metadata(&self) -> &LegacyMetadata {
        &self.metadata
    }
}
