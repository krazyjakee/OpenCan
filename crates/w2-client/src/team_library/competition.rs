//! Original ordinary pool columns and46ad69 comparison, without crediting a
//! result or normalizing imported history. Persistent credit has its own seam.
use super::{LibraryTeam, TeamLibrary};
use std::cmp::Ordering;
use w2_formats::team::{TeamPool, TeamRecord};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamCompetitionHistory {
    pub played: i32,
    pub won: i32,
    pub lost: i32,
    pub drawn: i32,
    pub kills: i32,
    pub killed: i32,
    pub difference: i32,
    pub points: i32,
}

impl TeamCompetitionHistory {
    ///46af5e columns1..7 read194/16c/168/178/17c/190/198.41f11b's
    ///win/loss/death and point writes corroborate those roles.45d6d5 reads
    ///the additional170 Drawn detail through memberac/DDx41f;174 remains raw.
    pub fn from_record(record: TeamRecord<'_>) -> Self {
        let bytes = record.raw_bytes();
        let word = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().expect("ST1 word"));
        Self {
            played: word(0x194),
            won: word(0x16c),
            lost: word(0x168),
            drawn: word(0x170),
            kills: word(0x178),
            killed: word(0x17c),
            difference: word(0x190),
            points: word(0x198),
        }
    }

    ///The complete detail formatter supplies eight numeric members. Seven
    ///have independent writer/column meanings;170/ac/41f is the additional
    ///Drawn detail alongside OnInit's Drawn label418. It is not a sortable
    ///column, nor permission to invent a normal-result increment for170.
    pub fn details(self) -> [(&'static str, i32); 8] {
        [
            ("Played", self.played),
            ("Won", self.won),
            ("Lost", self.lost),
            ("Drawn", self.drawn),
            ("Kills", self.kills),
            ("Killed", self.killed),
            ("Difference", self.difference),
            ("Points", self.points),
        ]
    }
    pub fn columns(self) -> [i32; 7] {
        [
            self.played,
            self.won,
            self.lost,
            self.kills,
            self.killed,
            self.difference,
            self.points,
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamRankingColumn {
    #[default]
    Name,
    Played,
    Won,
    Lost,
    Kills,
    Killed,
    Difference,
    Points,
}

impl TeamRankingColumn {
    pub const ALL: [Self; 8] = [
        Self::Name,
        Self::Played,
        Self::Won,
        Self::Lost,
        Self::Kills,
        Self::Killed,
        Self::Difference,
        Self::Points,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Team name",
            Self::Played => "Played",
            Self::Won => "Won",
            Self::Lost => "Lost",
            Self::Kills => "Kills",
            Self::Killed => "Killed",
            Self::Difference => "Difference",
            Self::Points => "Points",
        }
    }

    ///Original subtraction wraps before its signed comparison. CPU words
    ///group first, even for name sorting; IDs and display text never replace
    ///the original narrow-byte name. This does not mutate physical pool order.
    pub fn compare_records(self, a: TeamRecord<'_>, b: TeamRecord<'_>) -> Ordering {
        let cpu = a.cpu_raw().wrapping_sub(b.cpu_raw());
        if cpu != 0 {
            return cpu.cmp(&0);
        }
        if self == Self::Name {
            return a
                .team_name()
                .unwrap_or(a.team_name_window())
                .cmp(b.team_name().unwrap_or(b.team_name_window()));
        }
        let a = TeamCompetitionHistory::from_record(a);
        let b = TeamCompetitionHistory::from_record(b);
        let result = match self {
            Self::Played => b.played.wrapping_sub(a.played),
            Self::Won => b.won.wrapping_sub(a.won),
            Self::Lost => a.lost.wrapping_sub(b.lost),
            Self::Kills => b.kills.wrapping_sub(a.kills),
            Self::Killed => a.killed.wrapping_sub(b.killed),
            Self::Difference => b.difference.wrapping_sub(a.difference),
            Self::Points => b.points.wrapping_sub(a.points),
            Self::Name => unreachable!(),
        };
        result.cmp(&0)
    }

    ///Return original physical indices in comparison order without replacing
    ///the pool or assigning new library IDs. Equal comparisons retain order.
    pub fn rank_pool(self, pool: TeamPool<'_>) -> Vec<usize> {
        rank_indices(pool.len(), |left, right| {
            self.compare_records(
                pool.record(left).expect("pool index"),
                pool.record(right).expect("pool index"),
            )
        })
    }
}

fn rank_indices(count: usize, mut compare: impl FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    let mut rows = Vec::with_capacity(count);
    for index in 0..count {
        let at = rows
            .iter()
            .position(|&previous| compare(index, previous).is_lt())
            .unwrap_or(rows.len());
        rows.insert(at, index);
    }
    rows
}

impl LibraryTeam {
    ///A frozen Setup pool can predate a completed statistics commit. Ignore
    ///only the seven proved credit words while resolving its saved identity;
    ///the full CPU word, names, bank and all unknown bytes must still match.
    pub(crate) fn matches_competition_record(&self, record: TeamRecord<'_>) -> bool {
        self.bytes
            .iter()
            .zip(record.raw_bytes())
            .enumerate()
            .all(|(at, (left, right))| {
                [0x168, 0x16c, 0x178, 0x17c, 0x190, 0x194, 0x198]
                    .iter()
                    .any(|start| (*start..*start + 4).contains(&at))
                    || left == right
            })
    }
    pub fn competition_history(&self) -> TeamCompetitionHistory {
        TeamCompetitionHistory::from_record(self.record())
    }
}

impl TeamLibrary {
    ///A bounded read-only ranking of the same native identities. Equal native
    ///comparisons retain physical order. Insertion uses the literal comparator
    ///without imposing a Rust Ord contract on overflow-shaped original words.
    pub fn ranked_teams(&self, column: TeamRankingColumn) -> Vec<&LibraryTeam> {
        rank_indices(self.teams.len(), |left, right| {
            column.compare_records(self.teams[left].record(), self.teams[right].record())
        })
        .into_iter()
        .map(|index| &self.teams[index])
        .collect()
    }
}

mod credit;
pub(crate) use credit::{CompetitionBinding, CompetitionCommit};
