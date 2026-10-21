//! Retained ordinary ST1 pool and explicit ordered setup selections.

use crate::StringErr;
use w2_formats::game_config::GameConfigRecord;
use w2_formats::team::{TeamPool, TeamRecord};

pub const TEAM_SELECTION_SLOTS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamImport {
    bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedTeam<'a> {
    pub slot: usize,
    pub pool_index: usize,
    pub record: TeamRecord<'a>,
}

/// Verified selected GAME fields, owning narrow bytes without guessing encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameTeamSummary {
    pub slot: usize,
    pub name: Vec<u8>,
    pub cpu_raw: i8,
    pub speech_bank: Vec<u8>,
    pub worm_names: [Vec<u8>; 8],
    pub worm_count_raw: u8,
}

pub fn selected_game_teams(game: &GameConfigRecord<'_>) -> Result<Vec<GameTeamSummary>, String> {
    let bytes = game.raw_bytes();
    let declared = usize::from(bytes[0x467]);
    if declared > TEAM_SELECTION_SLOTS {
        return Err("GAME declares more than six selected teams".to_owned());
    }
    let mut teams = Vec::new();
    teams
        .try_reserve_exact(TEAM_SELECTION_SLOTS)
        .map_err(|_| "Could not retain team summaries".to_owned())?;
    for slot in 0..TEAM_SELECTION_SLOTS {
        let entry = &bytes[0x468 + slot * 0x108..0x468 + (slot + 1) * 0x108];
        if entry[2] == 0 {
            continue;
        }
        let name = terminated(&entry[2..19], "GAME team name")?;
        let bank = terminated(&entry[0x44..0x65], "GAME speech bank")?;
        let mut worms: [Vec<u8>; 8] = std::array::from_fn(|_| Vec::new());
        for (index, worm) in worms.iter_mut().enumerate() {
            let start = 0x68 + index * 0x14;
            worm.extend_from_slice(terminated(&entry[start..start + 17], "GAME worm name")?);
        }
        teams.push(GameTeamSummary {
            slot,
            name: name.to_vec(),
            cpu_raw: entry[0] as i8,
            speech_bank: bank.to_vec(),
            worm_names: worms,
            worm_count_raw: entry[0x106],
        });
    }
    if teams.len() != declared {
        return Err("GAME selected count disagrees with physical entries".to_owned());
    }
    Ok(teams)
}

impl TeamImport {
    /// Import every stored record, including inactive/unselected records.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        TeamPool::parse(bytes).string_err()?;
        let mut retained = Vec::new();
        retained
            .try_reserve_exact(bytes.len())
            .map_err(|_| "Could not retain the team pool".to_owned())?;
        retained.extend_from_slice(bytes);
        Ok(Self { bytes: retained })
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn pool(&self) -> TeamPool<'_> {
        TeamPool::parse(&self.bytes).expect("owned checked pool")
    }

    /// Original normal-match selectors are six signed physical pool indices.
    /// Exactly -1 is a hole. Neither file size nor serialized +18c selects teams.
    pub fn selected(
        &self,
        selectors: [i32; TEAM_SELECTION_SLOTS],
    ) -> Result<Vec<SelectedTeam<'_>>, String> {
        let pool = self.pool();
        let mut selected = Vec::<SelectedTeam<'_>>::new();
        selected
            .try_reserve_exact(TEAM_SELECTION_SLOTS)
            .map_err(|_| "Could not retain selected teams".to_owned())?;
        for (slot, index) in selectors.into_iter().enumerate() {
            if index == -1 {
                continue;
            }
            let index = usize::try_from(index)
                .map_err(|_| format!("Team slot {} has invalid pool index {index}", slot + 1))?;
            let record = pool.record(index).string_err()?;
            let name = record.team_name().string_err()?;
            if name.is_empty() || name.len() > 16 {
                return Err(format!(
                    "Selected team {} needs a nonempty name of at most 16 narrow bytes",
                    index + 1
                ));
            }
            for prior in &selected {
                if prior.record.team_name().string_err()? == name {
                    return Err(
                        "Selected team names must be distinct (original byte comparison)"
                            .to_owned(),
                    );
                }
            }
            if record.speech_bank().string_err()?.len() > 32 {
                return Err(format!(
                    "Selected team {} has an unsupported long speech-bank name",
                    index + 1
                ));
            }
            for worm in 0..8 {
                if record.worm_name(worm).string_err()?.len() > 16 {
                    return Err(format!(
                        "Selected team {} worm {} has an unsupported long name",
                        index + 1,
                        worm + 1
                    ));
                }
            }
            selected.push(SelectedTeam {
                slot,
                pool_index: index,
                record,
            });
        }
        Ok(selected)
    }

    /// Reconcile the supported GAME's ordered physical team entries with this
    /// pool through the constructor's exact byte names, CPU and worm fields.
    /// Ambiguous identity diagnoses; +18c is deliberately never an identity.
    pub fn selectors_for_game(&self, bytes: &[u8]) -> Result<[i32; TEAM_SELECTION_SLOTS], String> {
        let game = GameConfigRecord::parse(bytes).string_err()?;
        let bytes = game.raw_bytes();
        let declared = usize::from(bytes[0x467]);
        if declared > TEAM_SELECTION_SLOTS {
            return Err("GAME declares more than six selected teams".to_owned());
        }
        let pool = self.pool();
        let mut selectors = [-1; TEAM_SELECTION_SLOTS];
        let mut count = 0;
        for (slot, selector) in selectors.iter_mut().enumerate() {
            let entry = &bytes[0x468 + slot * 0x108..0x468 + (slot + 1) * 0x108];
            if entry[2] == 0 {
                continue;
            }
            count += 1;
            let name = terminated(&entry[2..19], "GAME team name")?;
            let mut candidate = None;
            for (index, record) in pool.records().enumerate() {
                if record.team_name().ok() == Some(name) {
                    if candidate.is_some() {
                        return Err(format!(
                            "GAME team slot {} matches multiple stored pool records",
                            slot + 1
                        ));
                    }
                    candidate = Some((index, record));
                }
            }
            let (index, record) = candidate.ok_or_else(|| {
                format!(
                    "GAME team slot {} has no exact stored pool identity",
                    slot + 1
                )
            })?;
            if entry[0] != record.negated_cpu_low_byte() {
                return Err(format!(
                    "GAME team slot {} disagrees with the stored CPU word",
                    slot + 1
                ));
            }
            for worm in 0..8 {
                let start = 0x68 + worm * 0x14;
                let name = terminated(&entry[start..start + 17], "GAME worm name")?;
                if name != record.worm_name(worm).string_err()? {
                    return Err(format!(
                        "GAME team slot {} worm {} disagrees with its stored pool record",
                        slot + 1,
                        worm + 1
                    ));
                }
            }
            let bank = terminated(&entry[0x44..0x65], "GAME speech-bank name")?;
            // 4270a8 clears the first bank byte when its local speech directory
            // is unavailable. An empty GAME assignment is therefore allowed.
            if !bank.is_empty() && bank != record.speech_bank().string_err()? {
                return Err(format!(
                    "GAME team slot {} has a different speech-bank assignment",
                    slot + 1
                ));
            }
            *selector = index as i32;
        }
        if count != declared {
            return Err("GAME selected-team count disagrees with its physical entries".to_owned());
        }
        self.selected(selectors)?;
        Ok(selectors)
    }
}

fn terminated<'a>(bytes: &'a [u8], field: &str) -> Result<&'a [u8], String> {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or_else(|| format!("{field} has no terminator in its supported constructor span"))?;
    Ok(&bytes[..end])
}
