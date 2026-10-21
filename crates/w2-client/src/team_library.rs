//! Bounded, lossless team library. Native identity is independent of ST1 slots.

use crate::editor_history::History;
use w2_formats::team::{MAX_TEAM_RECORDS, TEAM_RECORD_BYTES, TeamPool, TeamRecord};

mod codec;
mod competition;
mod legacy;
mod starters;
mod store;
use crate::StringErr;
pub(crate) use competition::{CompetitionBinding, CompetitionCommit};
pub use competition::{TeamCompetitionHistory, TeamRankingColumn};
pub use store::{FILE_NAME, TeamStore};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryTeam {
    id: u64,
    bytes: [u8; TEAM_RECORD_BYTES],
}

impl LibraryTeam {
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn record(&self) -> TeamRecord<'_> {
        TeamRecord::parse(&self.bytes).expect("fixed record")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamLibrary {
    next_id: u64,
    next_competition_id: u64,
    last_competition_digest: [u8; 32],
    teams: Vec<LibraryTeam>,
}

impl Default for TeamLibrary {
    fn default() -> Self {
        Self {
            next_id: 1,
            next_competition_id: 1,
            last_competition_digest: [0; 32],
            teams: Vec::new(),
        }
    }
}

impl TeamLibrary {
    pub fn teams(&self) -> &[LibraryTeam] {
        &self.teams
    }
    pub fn team(&self, id: u64) -> Result<&LibraryTeam, String> {
        self.teams
            .iter()
            .find(|team| team.id == id)
            .ok_or_else(|| "Choose a team first.".to_owned())
    }
    fn append(
        &mut self,
        records: impl IntoIterator<Item = [u8; TEAM_RECORD_BYTES]>,
    ) -> Result<Vec<u64>, String> {
        let records: Vec<_> = records.into_iter().collect();
        if self.teams.len() + records.len() > MAX_TEAM_RECORDS {
            return Err("The team library holds at most 100 teams.".to_owned());
        }
        let next = self
            .next_id
            .checked_add(records.len() as u64)
            .ok_or("Team identity space is exhausted.")?;
        let ids: Vec<_> = (self.next_id..next).collect();
        self.teams.extend(
            records
                .into_iter()
                .zip(&ids)
                .map(|(bytes, id)| LibraryTeam { id: *id, bytes }),
        );
        self.next_id = next;
        Ok(ids)
    }
    /// Append physical records, never replace an existing library on import.
    /// An empty original pool is a successful no-op. Unknown fields stay exact.
    pub fn import(&mut self, bytes: &[u8]) -> Result<Vec<u64>, String> {
        let pool = TeamPool::parse(bytes).string_err()?;
        self.append(
            pool.records()
                .map(|record| record.raw_bytes().try_into().expect("record size")),
        )
    }
    pub fn pool_bytes(&self) -> Vec<u8> {
        self.teams.iter().flat_map(|team| team.bytes).collect()
    }
    /// Resolve native IDs to the physical indices of this exact exported pool.
    pub fn selectors(&self, ids: [Option<u64>; 6]) -> Result<[i32; 6], String> {
        let mut slots = [-1; 6];
        for (slot, id) in ids.into_iter().enumerate() {
            if let Some(id) = id {
                slots[slot] = self
                    .teams
                    .iter()
                    .position(|team| team.id == id)
                    .ok_or("A selected team was deleted. Choose its replacement.")?
                    as i32;
            }
        }
        // Reuse the installed setup consumer's byte comparison and bounds.
        crate::team_import::TeamImport::from_bytes(&self.pool_bytes())?.selected(slots)?;
        Ok(slots)
    }
}

/// A bounded undo history for the current visit. Save advances the Cancel
/// baseline only after durable replacement succeeds; failed saves retain edits.
#[derive(Clone, Debug)]
pub struct TeamEditor {
    saved: TeamLibrary,
    working: TeamLibrary,
    history: History<(TeamLibrary, Vec<u64>), 32>,
    new_controller_ids: Vec<u64>,
}

impl TeamEditor {
    pub fn new(library: TeamLibrary) -> Self {
        Self {
            saved: library.clone(),
            working: library,
            history: History::default(),
            new_controller_ids: Vec::new(),
        }
    }
    pub fn library(&self) -> &TeamLibrary {
        &self.working
    }
    ///481a84 disables the opposite radio for existing records; only a new
    ///record's first accepted edit chooses its controller kind. Untouched
    ///imported CPU words remain lossless, including unsupported AI domains.
    pub fn controller_kind_editable(&self, id: u64) -> bool {
        self.new_controller_ids.contains(&id)
    }
    pub fn dirty(&self) -> bool {
        self.working != self.saved
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    fn change<T>(
        &mut self,
        action: impl FnOnce(&mut TeamLibrary, &mut Vec<u64>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut next = self.working.clone();
        let mut new_ids = self.new_controller_ids.clone();
        let result = action(&mut next, &mut new_ids)?;
        if next != self.working || new_ids != self.new_controller_ids {
            self.history.push((
                std::mem::replace(&mut self.working, next),
                std::mem::replace(&mut self.new_controller_ids, new_ids),
            ));
        }
        Ok(result)
    }
    pub fn import(&mut self, bytes: &[u8]) -> Result<Vec<u64>, String> {
        self.change(|library, _| library.import(bytes))
    }
    pub fn create(&mut self) -> Result<u64, String> {
        let mut bytes = [0; TEAM_RECORD_BYTES];
        bytes[2..11].copy_from_slice(b"New team\0");
        bytes[0x44..0x4c].copy_from_slice(b"Default\0");
        for worm in 0..8 {
            let name = format!("Worm {}", worm + 1);
            let start = 0x68 + worm * 0x14;
            bytes[start..start + name.len()].copy_from_slice(name.as_bytes());
        }
        bytes[0x188..0x18c].copy_from_slice(&1u32.to_le_bytes());
        self.change(|library, new_ids| {
            let id = library.append([bytes])?[0];
            new_ids.push(id);
            Ok(id)
        })
    }
    pub fn duplicate(&mut self, id: u64) -> Result<u64, String> {
        self.change(|library, new_ids| {
            let mut bytes = library.team(id)?.bytes;
            //4827e5 new-record branch clears the worm counters and all nine
            //history words. A new native identity must not inherit credit.
            bytes[0x108..0x180].fill(0);
            bytes[0x190..0x19c].fill(0);
            bytes[0x188..0x18c].copy_from_slice(&1u32.to_le_bytes());
            let id = library.append([bytes])?[0];
            new_ids.push(id);
            Ok(id)
        })
    }
    pub fn delete(&mut self, id: u64) -> Result<(), String> {
        self.change(|library, new_ids| {
            library.team(id)?;
            new_ids.retain(|candidate| *candidate != id);
            library.teams.retain(|team| team.id != id);
            Ok(())
        })
    }
    pub fn edit(&mut self, id: u64, fields: &TeamFields) -> Result<(), String> {
        self.change(|library, new_ids| {
            let mut bytes = library.team(id)?.bytes;
            let previous = TeamFields::from_record(TeamRecord::parse(&bytes).expect("fixed record"));
            if fields.cpu != previous.cpu {
                if !new_ids.contains(&id) && (fields.cpu == 0) != (previous.cpu == 0) {
                    return Err("An existing team's Human/Computer controller kind cannot change.".to_owned());
                }
                if fields.cpu != 0 && !(1..=100).contains(&fields.cpu) {
                    return Err("Choose a computer difficulty from 1 to 100.".to_owned());
                }
            }
            // Touch only changed fields; untouched invalid/high-byte strings and
            // every unproved byte survive unrelated edits and native restarts.
            for (old, value, start, maximum, required) in [
                (&previous.name, &fields.name, 2, 16, true),
                (&previous.bank, &fields.bank, 0x44, 32, false),
            ].into_iter().chain((0..8).map(|worm| (
                &previous.worms[worm], &fields.worms[worm], 0x68 + worm * 0x14, 16, false
            ))) {
                if old != value {
                    let value = parse_narrow(value)?;
                    if value.len() > maximum || (required && value.is_empty()) || value.contains(&0) {
                        return Err(format!("Names need 1–16 bytes; worm names allow 0–16 and speech banks 0–32. NUL is not allowed (field limit {maximum})."));
                    }
                    bytes[start..start + value.len()].copy_from_slice(&value);
                    bytes[start + value.len()] = 0;
                }
            }
            bytes[0x180..0x184].copy_from_slice(&fields.cpu.to_le_bytes());
            library.teams.iter_mut().find(|team| team.id == id).expect("checked identity").bytes = bytes;
            new_ids.retain(|candidate| *candidate != id);
            Ok(())
        })
    }
    pub fn undo(&mut self) -> bool {
        let next_id = self.working.next_id;
        let mut state = (
            std::mem::take(&mut self.working),
            std::mem::take(&mut self.new_controller_ids),
        );
        let undone = self.history.undo(&mut state);
        (self.working, self.new_controller_ids) = state;
        // A stale match selection must never alias a different team after
        // undoing creation/import and allocating another working record.
        self.working.next_id = self.working.next_id.max(next_id);
        undone
    }
    pub fn cancel(&mut self) {
        self.working.clone_from(&self.saved);
        self.new_controller_ids.clear();
        self.history.clear();
    }

    /// A background save acknowledges its exact captured owner, even if later
    /// edits exist. Those edits must remain dirty rather than be claimed saved.
    pub fn saved_snapshot(&mut self, library: TeamLibrary) {
        self.new_controller_ids
            .retain(|id| library.team(*id).is_err());
        self.saved = library;
        self.history.clear();
    }
}

/// Explicit Windows-1252 display profile, with reversible byte escapes for
/// backslashes, controls and undefined bytes. Imported records stay unchanged;
/// displaying an accent never normalizes or replaces its original narrow byte.
pub fn display_narrow(bytes: &[u8]) -> String {
    let mut output = String::new();
    for &byte in bytes {
        if byte == b'\\' {
            output.push_str("\\\\");
        } else if let Ok(decoded) = w2_formats::legacy_text::decode_windows1252(&[byte])
            && !decoded.chars().any(char::is_control)
        {
            output.push_str(&decoded);
        } else {
            output.push_str(&format!("\\x{byte:02X}"));
        }
    }
    output
}

fn parse_narrow(text: &str) -> Result<Vec<u8>, String> {
    // A supported escaped byte needs at most four UTF-8 source bytes. Bound
    // the temporary conversion before encoding, retaining the smaller32-byte
    // field bound after escape parsing (and16 for names at the edit owner).
    if text.len() > 32 * 4 {
        return Err("A team field exceeds 32 Windows-1252 bytes.".to_owned());
    }
    let encoded = w2_formats::legacy_text::encode_windows1252(text)
        .map_err(|error| format!("Team fields use Windows-1252 or \\xHH: {error}"))?;
    let mut output = Vec::new();
    let mut bytes = encoded.into_iter();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => match bytes.next() {
                Some(b'\\') => output.push(b'\\'),
                Some(b'x') => {
                    let high = bytes.next().and_then(|b| char::from(b).to_digit(16));
                    let low = bytes.next().and_then(|b| char::from(b).to_digit(16));
                    let (high, low) = high
                        .zip(low)
                        .ok_or("Use \\xHH for an original narrow byte.")?;
                    output.push((high * 16 + low) as u8);
                }
                _ => return Err("Use \\\\ for a backslash or \\xHH for a narrow byte.".to_owned()),
            },
            _ => output.push(byte),
        }
        if output.len() > 32 {
            return Err("A team field exceeds 32 Windows-1252 bytes.".to_owned());
        }
    }
    Ok(output)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamFields {
    pub name: String,
    pub bank: String,
    pub worms: [String; 8],
    pub cpu: i32,
}
impl TeamFields {
    pub fn from_record(record: TeamRecord<'_>) -> Self {
        Self {
            name: display_narrow(record.team_name().unwrap_or(record.team_name_window())),
            bank: display_narrow(record.speech_bank().unwrap_or(record.speech_bank_window())),
            worms: std::array::from_fn(|i| {
                display_narrow(
                    record
                        .worm_name(i)
                        .unwrap_or(record.worm_name_window(i).expect("eight slots")),
                )
            }),
            cpu: record.cpu_raw(),
        }
    }
}
