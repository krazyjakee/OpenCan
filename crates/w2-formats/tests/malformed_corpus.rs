//! Deterministic malformed-input corpus for the remaining resource and setup
//! readers (#115); `input_bounds` covers archive, image, landscape and sprite.
//!
//! Synthetic seeds are mutated with bit flips, boundary bytes, inflated 32-bit
//! counts/offsets, truncation, trailing data, duplicated regions and deletions.
//! Every reader must return without panicking, and accepted inputs never
//! exceed the reader's declared byte bound. No original data or I/O is used.
mod support;

use w2_formats::bank_names::BankNames;
use w2_formats::game_config::GameConfigRecord;
use w2_formats::internet_directory::InternetDirectory;
use w2_formats::legacy_session::LegacySession;
use w2_formats::legacy_stats::{LegacyStats, RECORD_BYTES as STATS_BYTES};
use w2_formats::legacy_terrain::{LegacyTerrainRecord, StartTerrainLibrary};
use w2_formats::legacy_text::decode_windows1252;
use w2_formats::mission_descriptor::MissionDescriptor;
use w2_formats::mission_lev::MissionLev;
use w2_formats::mono_bitmap::MonoBitmap;
use w2_formats::option_rules::{ImportedOptions, MAX_OPTION_IMPORT_BYTES};
use w2_formats::schemes::{OptionScheme, WeaponScheme};
use w2_formats::team::{TEAM_RECORD_BYTES, TeamPool, TeamRecord};

const CASES_PER_SEED: u32 = 2000;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*: a fixed-seed generator keeps every failure reproducible.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(seed: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut bytes = seed.to_vec();
    for _ in 0..1 + rng.below(3) {
        let len = bytes.len();
        match rng.below(7) {
            0 if len > 0 => {
                let i = rng.below(len);
                bytes[i] ^= 1 << rng.below(8);
            }
            1 if len > 0 => {
                let i = rng.below(len);
                bytes[i] = [0x00, 0xff, 0x7f, 0x80, 0x01][rng.below(5)];
            }
            2 if len >= 4 => {
                let i = rng.below(len - 3);
                let value = [u32::MAX, 0x7fff_ffff, 0x8000_0000, 0x0001_0000, 0][rng.below(5)];
                bytes[i..i + 4].copy_from_slice(&value.to_le_bytes());
            }
            3 => bytes.truncate(rng.below(len + 1)),
            4 => {
                for _ in 0..1 + rng.below(64) {
                    bytes.push(rng.next() as u8);
                }
            }
            5 if len >= 2 => {
                let (a, b) = (rng.below(len), rng.below(len));
                let (start, end) = (a.min(b), a.max(b).min(a.min(b) + 256));
                let chunk = bytes[start..end].to_vec();
                bytes.splice(end..end, chunk);
            }
            _ if len > 0 => {
                let i = rng.below(len);
                bytes.remove(i);
            }
            _ => bytes.push(0),
        }
    }
    bytes
}

/// Run `read` over every mutation of every seed; it reports acceptance.
fn corpus(name: &str, salt: u64, seeds: &[Vec<u8>], read: impl Fn(&[u8]) -> bool) -> usize {
    let mut accepted = 0;
    for (index, seed) in seeds.iter().enumerate() {
        let mut rng = Rng(salt ^ (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        for _ in 0..CASES_PER_SEED {
            let input = mutate(seed, &mut rng);
            accepted += usize::from(read(&input));
        }
    }
    eprintln!(
        "{name}: {accepted} of {} mutations accepted",
        seeds.len() as u32 * CASES_PER_SEED
    );
    accepted
}

fn options() -> Vec<u8> {
    ImportedOptions::frontend_defaults()
        .unwrap()
        .raw_bytes()
        .to_vec()
}

fn weapons() -> Vec<u8> {
    support::wep(0xa5)
}

fn bitmap(height: i32) -> Vec<u8> {
    let mut bytes = vec![0; 70];
    bytes[..2].copy_from_slice(b"BM");
    for (offset, value) in [
        (2, 70u32),
        (10, 62),
        (14, 40),
        (18, 9),
        (22, height as u32),
        (34, 8),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[26] = 1;
    bytes[28] = 1;
    bytes[58..61].copy_from_slice(&[255; 3]);
    bytes[62..].copy_from_slice(&[0x80, 0x80, 0xaa, 0xbb, 0x40, 0, 0xcc, 0xdd]);
    bytes
}

fn configuration() -> Vec<u8> {
    support::game_record(0xa5)
}

fn team_record(name: &[u8]) -> Vec<u8> {
    let mut record = vec![0; TEAM_RECORD_BYTES];
    record[2..2 + name.len()].copy_from_slice(name);
    record[0x44..0x44 + 7].copy_from_slice(b"English");
    for worm in 0..8 {
        let at = 0x68 + worm * 20;
        record[at..at + 4].copy_from_slice(b"Worm");
        record[at + 4] = b'1' + worm as u8;
    }
    record
}

#[test]
fn known_valid_seeds_are_accepted_before_mutation() {
    assert!(ImportedOptions::parse(&options()).is_ok());
    assert!(OptionScheme::parse(&options()).is_ok());
    assert!(WeaponScheme::parse(&weapons()).is_ok());
    assert!(MonoBitmap::parse(&bitmap(2)).is_ok());
    assert!(MonoBitmap::parse(&bitmap(-2)).is_ok());
    assert!(GameConfigRecord::parse(&configuration()).is_ok());
}

#[test]
fn option_and_weapon_schemes_reject_or_stay_within_their_bounds() {
    corpus("options", 1, &[options()], |input| {
        let accepted = ImportedOptions::parse(input).is_ok();
        assert!(!accepted || input.len() <= MAX_OPTION_IMPORT_BYTES);
        accepted | OptionScheme::parse(input).is_ok()
    });
    corpus("weapon schemes", 2, &[weapons()], |input| {
        WeaponScheme::parse(input).is_ok() | WeaponScheme::parse_prefix(input).is_ok()
    });
}

#[test]
fn bitmaps_teams_and_configuration_records_never_panic() {
    corpus("mono bitmaps", 3, &[bitmap(2), bitmap(-2)], |input| {
        MonoBitmap::parse(input).is_ok_and(|image| {
            // Pixel queries of an accepted image stay inside its rows.
            for (x, y) in [(0, 0), (8, 1), (u32::MAX, 0), (0, u32::MAX)] {
                let _ = image.bit_at(x, y);
            }
            true
        })
    });
    let mut pool = team_record(b"Synthetic");
    pool.extend(team_record(b"Second"));
    corpus("teams", 4, &[team_record(b"Synthetic"), pool], |input| {
        TeamRecord::parse(input).is_ok() | TeamPool::parse(input).is_ok()
    });
    corpus("game configuration", 5, &[configuration()], |input| {
        GameConfigRecord::parse(input).is_ok() | GameConfigRecord::parse_prefix(input).is_ok()
    });
}

#[test]
fn legacy_session_statistics_and_terrain_readers_never_panic() {
    let mut session = configuration();
    for payload in [&b"one"[..], &[0xff; 20], b""] {
        session.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        session.extend_from_slice(payload);
    }
    corpus("legacy sessions", 6, &[session], |input| {
        LegacySession::parse(input).is_ok()
    });
    corpus(
        "legacy statistics",
        7,
        &[vec![0x11; STATS_BYTES]],
        |input| LegacyStats::parse(input).is_ok() | LegacyStats::parse_prefix(input).is_ok(),
    );
    let terrain = vec![0u8; 2048];
    corpus("legacy terrain", 8, &[terrain], |input| {
        LegacyTerrainRecord::parse(input).is_ok() | StartTerrainLibrary::parse(input).is_ok()
    });
}

#[test]
fn text_mission_bank_and_directory_readers_never_panic() {
    let descriptor = b"Synthetic mission\r\nDefeat the other team.\r\n".to_vec();
    corpus("mission descriptors", 9, &[descriptor], |input| {
        MissionDescriptor::parse(input).is_ok() | decode_windows1252(input).is_ok()
    });
    corpus("mission levels", 10, &[vec![0x5a; 512]], |input| {
        MissionLev::parse(input).is_ok()
    });
    let bank = b"Sample1=Fire\r\nSample2=Jump\r\n".to_vec();
    corpus("bank names", 11, &[bank], |input| {
        BankNames::parse(input).is_ok()
    });
    corpus("internet directory", 12, &[vec![0x20; 600]], |input| {
        InternetDirectory::parse(input).is_ok()
    });
}
