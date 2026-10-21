//! Bounded deterministic fuzz/property targets. Every input is generated here;
//! no originals, fixture files, filesystem writes or external fuzz dependency.
use w2_assets::AssetPath;
use w2_formats::archive::{BUCKETS, Directory, name_bucket};
use w2_formats::game_config::{GameConfigRecord, LAYOUT_TAG, RECORD_BYTES};
use w2_formats::sprite::{MAX_DECODED_BYTES, SpriteEnvelope, decode_team17};
use w2_formats::sprite_layout::SpriteLayout;
use w2_formats::theme_sprite::PlainThemeSprite;

mod support;
use support::sprite;

struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as u32
    }
}

fn archive(count: usize) -> Vec<u8> {
    let mut bytes = b"DIR\x1a\0\0\0\0\0\0\0\0".to_vec();
    bytes.resize(12 + count, 0x42); // Independent opaque one-byte payloads.
    let base = bytes.len();
    let table = 4 + BUCKETS * 4;
    bytes.resize(base + table, 0);
    bytes[base..base + 4].copy_from_slice(&10_u32.to_le_bytes());
    let mut previous = [None; BUCKETS];
    for index in 0..count {
        let name = format!("synthetic{index:04}.dat");
        let bucket = name_bucket(&name);
        let node = bytes.len() - base;
        let pointer = previous[bucket].unwrap_or(4 + bucket * 4);
        bytes[base + pointer..base + pointer + 4].copy_from_slice(&(node as u32).to_le_bytes());
        previous[bucket] = Some(node);
        bytes.extend_from_slice(&0_u32.to_le_bytes());
        bytes.extend_from_slice(&(12_u32 + index as u32).to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        while !(bytes.len() - base).is_multiple_of(4) {
            bytes.push(0);
        }
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes[8..12].copy_from_slice(&(base as u32).to_le_bytes());
    bytes
}

#[test]
fn archive_cardinality_offsets_and_cycles_have_bounded_results() {
    for count in 0..=64 {
        let bytes = archive(count);
        let directory = Directory::parse(&bytes).unwrap();
        assert_eq!(directory.entries().len(), count);
        for entry in directory.entries() {
            assert_eq!(entry.data, [0x42]);
            assert!(entry.offset + entry.data.len() <= directory.index_offset);
        }
        // Every truncated envelope must fail, including a missing index byte.
        for end in [0, 3, 7, 11, bytes.len() - 1] {
            assert!(Directory::parse(&bytes[..end]).is_err());
        }
    }
    let bytes = archive(1);
    let base = 13;
    let node = 4 + BUCKETS * 4;
    for value in [0_u32, 1, 11, u32::MAX] {
        let mut changed = bytes.clone();
        changed[8..12].copy_from_slice(&value.to_le_bytes());
        assert!(Directory::parse(&changed).is_err());
    }
    for field in [node + 4, node + 8] {
        // Payload offset and length.
        for value in [u32::MAX, bytes.len() as u32] {
            let mut changed = bytes.clone();
            changed[base + field..base + field + 4].copy_from_slice(&value.to_le_bytes());
            assert!(Directory::parse(&changed).is_err());
        }
    }
    let mut cycle = bytes;
    cycle[base + node..base + node + 4].copy_from_slice(&(node as u32).to_le_bytes());
    assert!(Directory::parse(&cycle).is_err());
    // Count fields in SPR cannot demand storage beyond the borrowed input.
    for offset in [254, 266] {
        // Auxiliary count and aggregate frame count.
        let mut changed = sprite(b"P");
        changed[offset..offset + 2].copy_from_slice(&u16::MAX.to_le_bytes());
        let envelope = SpriteEnvelope::parse(&changed).unwrap();
        assert!(SpriteLayout::parse(&envelope).is_err());
    }
}

#[test]
fn compressed_streams_match_independent_forward_copy_oracle() {
    let mut random = Generator(0x72a5_843f_efa9_105d);
    for _ in 0..256 {
        let mut compressed = Vec::new();
        let mut expected = Vec::new();
        for _ in 0..64 {
            if expected.is_empty() || random.next().is_multiple_of(3) {
                let literal = (random.next() & 0x7f) as u8;
                compressed.push(literal);
                expected.push(literal);
            } else {
                let distance = 1 + random.next() as usize % expected.len().min(2048);
                let count = 3 + random.next() as usize % 15;
                let packed = distance - 1;
                compressed.push(0x80 | (((count - 2) as u8) << 3) | ((packed >> 8) as u8));
                compressed.push(packed as u8);
                for _ in 0..count {
                    expected.push(expected[expected.len() - distance]);
                }
            }
        }
        compressed.extend_from_slice(&[0x80, 0]);
        assert!(expected.len() <= 64 * 17);
        assert_eq!(
            decode_team17(&compressed, expected.len()).unwrap(),
            expected
        );
        assert!(decode_team17(&compressed, expected.len() + 1).is_err());
        assert!(decode_team17(&compressed, expected.len() - 1).is_err());
        assert!(decode_team17(&compressed[..compressed.len() - 1], expected.len()).is_err());
        compressed.push(0);
        assert!(decode_team17(&compressed, expected.len()).is_err());
    }
    for command in 0x88_u8..=0xff {
        // With no history every short back-reference is invalid.
        assert!(decode_team17(&[command, 0, 0x80, 0], 32).is_err());
    }
    assert!(decode_team17(&[0x80, 0], MAX_DECODED_BYTES + 1).is_err());
    assert!(decode_team17(&[0x80, 0], usize::MAX).is_err());
}

#[test]
fn path_mutations_preserve_normalization_or_reject_traversal_and_aliases() {
    for count in 1..=32 {
        let path = vec!["Synthetic"; count].join("\\");
        let parsed = AssetPath::parse(&path).unwrap();
        assert_eq!(AssetPath::parse(parsed.as_str()).unwrap(), parsed);
        assert_eq!(
            AssetPath::parse(&path.to_ascii_lowercase())
                .unwrap()
                .case_key(),
            parsed.case_key()
        );
        for suffix in [
            "/../escape",
            "/./escape",
            "/NUL.txt",
            "/file.",
            "/file ",
            "/file:stream",
            //Outside the admitted Windows-1252 repertoire.
            "/日本",
        ] {
            assert!(AssetPath::parse(&format!("{path}{suffix}")).is_err());
        }
        //Supported Windows-1252 legacy names keep their exact spelling, within
        //the same32-component depth bound as every other path.
        if count < 32 {
            let accented = AssetPath::parse(&format!("{path}/é")).unwrap();
            assert!(accented.as_str().ends_with("/é"));
        }
    }
    for length in [256, 4096, 4097] {
        assert!(AssetPath::parse(&"a".repeat(length)).is_err());
    }
    let mut random = Generator(0x17da_9519_acd3_110e);
    for _ in 0..512 {
        let length = random.next() as usize % 128;
        let path: String = (0..length)
            .map(|_| char::from((random.next() & 0x7f) as u8))
            .collect();
        if let Ok(parsed) = AssetPath::parse(&path) {
            assert!(parsed.as_str().len() <= 128);
            assert_eq!(AssetPath::parse(parsed.as_str()).unwrap(), parsed);
        }
    }
}

#[test]
fn unsupported_layouts_markers_and_length_profiles_fail_explicitly() {
    let mut game = vec![0; RECORD_BYTES];
    game[..4].copy_from_slice(b"GAME");
    game[4..8].copy_from_slice(&(RECORD_BYTES as u32).to_le_bytes());
    for low in 0..=255_u32 {
        let tag = 0x500 | low;
        game[8..12].copy_from_slice(&tag.to_le_bytes());
        assert_eq!(GameConfigRecord::parse(&game).is_ok(), tag == LAYOUT_TAG);
    }
    for high in 0..=255_u16 {
        let marker = (high << 8) | 8;
        let mut changed = sprite(b"P");
        changed[10..12].copy_from_slice(&marker.to_le_bytes());
        assert_eq!(SpriteEnvelope::parse(&changed).is_ok(), marker == 0xc008);
        // This compressed fixture is never a valid plain-theme record.
        assert!(PlainThemeSprite::parse(&changed).is_err());
    }
    for length in 7..=140 {
        let mut option = vec![0; length];
        option[..7].copy_from_slice(b"OPTFILE");
        assert_eq!(
            w2_formats::schemes::OptionScheme::parse(&option).is_ok(),
            matches!(length, 131 | 135)
        );
    }
}

#[test]
fn seeded_byte_mutations_do_not_panic_or_expand_beyond_requested_output() {
    let seeds = [archive(2), sprite(b"P")];
    let mut random = Generator(0xea20_5993_bd1e_442f);
    for _ in 0..1024 {
        let mut bytes = seeds[random.next() as usize % seeds.len()].clone();
        for _ in 0..4 {
            let offset = random.next() as usize % bytes.len();
            bytes[offset] = random.next() as u8;
        }
        if let Ok(directory) = Directory::parse(&bytes) {
            assert!(directory.entries().len() <= bytes.len() / 16);
        }
        if let Ok(envelope) = SpriteEnvelope::parse(&bytes)
            && let Ok(layout) = SpriteLayout::parse(&envelope)
        {
            assert!(layout.frame_records().len() <= bytes.len());
            for frame in layout.frames() {
                let _ = (frame.left, frame.top, frame.right, frame.bottom);
            }
        }
        let _ = PlainThemeSprite::parse(&bytes);
        let _ = w2_formats::image::ImageRecord::parse(&bytes);
        let _ = w2_formats::landscape::LandscapeRecord::parse(&bytes);
        let _ = GameConfigRecord::parse(&bytes);
        let expected = random.next() as usize % 512;
        if let Ok(decoded) = decode_team17(&bytes[..bytes.len().min(128)], expected) {
            assert_eq!(decoded.len(), expected);
        }
    }
}
