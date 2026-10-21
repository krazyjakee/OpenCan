//! Next-batch integration input: primary must register legacy modules before
//! discovering this target in Cargo checks or including it in publication.
//! Generated fixtures only. Each group accounts for complete source inputs and
//! unchanged-byte snapshots; tiny expected payloads also fit the 65,536-byte cap.

mod support;

use w2_formats::ReadError;
use w2_formats::game_config::{GameConfigError, GameConfigRecord, RECORD_BYTES as CONFIG_BYTES};
use w2_formats::legacy_session::{LegacyEventBlocks, LegacySession, LegacySessionError};
use w2_formats::legacy_stats::{LegacyStats, RECORD_BYTES as STATS_BYTES};

const GROUP_BYTE_BUDGET: usize = 65_536;

fn configuration() -> Vec<u8> {
    support::game_record(0xa5)
}

/// Encode test-owned expectations before invoking any production reader.
fn append_frame(bytes: &mut Vec<u8>, payload: &[u8]) -> (usize, usize) {
    assert!(payload.len() <= 32);
    bytes.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_le_bytes());
    let start = bytes.len();
    bytes.extend_from_slice(payload);
    (start, bytes.len())
}

#[test]
fn generated_session_payloads_compose_in_exact_order_without_reinterpreting_headerlike_bytes() {
    let supported_header = [b'G', b'A', b'M', b'E', 0xd4, 0x0c, 0, 0, 0, 5, 0, 0];
    let patterns: [&[u8]; 6] = [
        b"",
        b"GAME",
        b"STAT",
        &supported_header,
        &[0xff, 0x80, 0, 0xfe],
        &[0; 4],
    ];
    let mut source_bytes = 0;
    let mut snapshot_and_expected_bytes = 0;
    for case in 0..8 {
        let generated: Vec<u8> = (0..=case)
            .map(|index| 0x80 ^ ((case as u8) << 3) ^ index as u8)
            .collect();
        let payloads = [b"".to_vec(), patterns[case % 6].to_vec(), generated];
        let mut bytes = configuration();
        let mut expected_spans = [(0, 0); 3];
        for (index, payload) in payloads.iter().enumerate() {
            expected_spans[index] = append_frame(&mut bytes, payload);
        }
        let original = bytes.clone();
        source_bytes += bytes.len();
        snapshot_and_expected_bytes +=
            original.len() + payloads.iter().map(Vec::len).sum::<usize>();
        assert!(source_bytes + snapshot_and_expected_bytes <= GROUP_BYTE_BUDGET);

        let session = LegacySession::parse(&bytes).unwrap();
        assert_eq!(session.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(
            session.configuration().raw_bytes(),
            &original[..CONFIG_BYTES]
        );
        assert_eq!(session.event_bytes(), &original[CONFIG_BYTES..]);
        let mut blocks = LegacyEventBlocks::new(session.event_bytes(), 32);
        for (payload, (start, end)) in payloads.iter().zip(expected_spans) {
            let actual = blocks.next_block().unwrap().unwrap();
            assert_eq!(actual, payload);
            assert_eq!(actual.as_ptr(), bytes[start..].as_ptr());
            assert_eq!(blocks.position(), end - CONFIG_BYTES);
            assert_eq!(blocks.remaining(), bytes.len() - end);
        }
        assert_eq!(blocks.next_block(), Ok(None));
        assert_eq!(blocks.position(), bytes.len() - CONFIG_BYTES);
        assert_eq!(session.raw_bytes(), &original);
        assert_eq!(bytes, original);
    }
    assert_eq!(source_bytes, 26_436);
    assert_eq!(snapshot_and_expected_bytes, 26_504);
}

#[test]
fn generated_bad_tails_after_varied_valid_frames_retain_the_last_complete_session_boundary() {
    let mut source_bytes = 0;
    let mut snapshot_bytes = 0;
    for case in 0..6 {
        let valid_payloads: [&[u8]; 3] = [b"", &[0xff, case as u8], b"STAT"];
        let frame_count = case % 3 + 1;
        let mut bytes = configuration();
        let mut spans = [(0, 0); 3];
        for index in 0..frame_count {
            spans[index] = append_frame(&mut bytes, valid_payloads[index]);
        }
        let boundary = bytes.len() - CONFIG_BYTES;
        match case {
            0 => bytes.extend_from_slice(&[7]),
            1 => bytes.extend_from_slice(&[7, 0, 0]),
            2 => bytes.extend_from_slice(&[5, 0, 0, 0, 0xaa]),
            3 => bytes.extend_from_slice(&u32::MAX.to_le_bytes()),
            4 => bytes.extend_from_slice(&[9, 0, 0, 0]),
            5 => bytes.extend_from_slice(&[2, 0, 0, 0, 0xbb]),
            _ => unreachable!(),
        }
        let original = bytes.clone();
        source_bytes += bytes.len();
        snapshot_bytes += original.len();
        assert!(source_bytes + snapshot_bytes + 6 * 16 <= GROUP_BYTE_BUDGET);

        // The supported prefix can retain any opaque tail; block validation is
        // a separate explicit request, not an eager session interpretation.
        let session = LegacySession::parse(&bytes).unwrap();
        let maximum = if case == 3 { u32::MAX } else { 8 };
        let mut blocks = LegacyEventBlocks::new(session.event_bytes(), maximum);
        for index in 0..frame_count {
            let actual = blocks.next_block().unwrap().unwrap();
            assert_eq!(actual, valid_payloads[index]);
            assert_eq!(actual.as_ptr(), bytes[spans[index].0..].as_ptr());
            assert_eq!(blocks.position(), spans[index].1 - CONFIG_BYTES);
        }
        assert_eq!(blocks.position(), boundary);
        let remaining = bytes.len() - CONFIG_BYTES - boundary;
        let error = blocks.next_block().unwrap_err();
        match case {
            0 | 1 => assert_eq!(
                error,
                LegacySessionError::Truncated(ReadError::Truncated {
                    offset: boundary,
                    requested: 4,
                    remaining
                })
            ),
            2 => assert_eq!(
                error,
                LegacySessionError::Truncated(ReadError::Truncated {
                    offset: boundary + 4,
                    requested: 5,
                    remaining: 1
                })
            ),
            3 => assert!(matches!(
                error,
                LegacySessionError::Truncated(_)
                    | LegacySessionError::BlockEndOverflow {
                        length: u32::MAX,
                        ..
                    }
                    | LegacySessionError::BlockLengthNotRepresentable {
                        length: u32::MAX,
                        ..
                    }
            )),
            4 => assert_eq!(
                error,
                LegacySessionError::BlockBudgetExceeded {
                    offset: boundary,
                    length: 9,
                    maximum: 8
                }
            ),
            5 => assert_eq!(
                error,
                LegacySessionError::Truncated(ReadError::Truncated {
                    offset: boundary + 4,
                    requested: 2,
                    remaining: 1
                })
            ),
            _ => unreachable!(),
        }
        for _ in 0..2 {
            assert_eq!(blocks.position(), boundary);
            assert_eq!(blocks.remaining(), remaining);
            assert_eq!(blocks.next_block().unwrap_err(), error);
        }
        assert_eq!(session.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(session.event_bytes(), &original[CONFIG_BYTES..]);
        assert_eq!(session.raw_bytes(), &original);
        assert_eq!(bytes, original);
    }
    assert_eq!(source_bytes, 19_790);
    assert_eq!(snapshot_bytes, 19_790);
}

#[test]
fn caller_requested_session_and_statistics_parsers_have_distinct_boundaries_on_the_same_bytes() {
    let word_cases = [
        (0_u32, i32::MIN, i32::MAX, -1_i32),
        (u32::MAX, -1, 0, 14),
        (0x8000_0000, 0, -1, i32::MIN),
        (0x7fff_ffff, i32::MAX, i32::MIN, i32::MAX),
        (0x89ab_cdef, 17, -23, 13),
        (1, -29, 31, 0),
    ];
    let predicate_words = [0_u32, 1, u32::MAX, 0x8000_0000, 0x7fff_ffff, 0x89ab_cdef];
    let mut source_bytes = 0;
    let mut snapshot_bytes = 0;
    for (case, (word, quotient_10, quotient_14, count)) in word_cases.into_iter().enumerate() {
        let mut bytes = vec![0x81 + case as u8; STATS_BYTES];
        support::game_header(&mut bytes);
        match case {
            0 | 1 => {}
            2 => bytes[..4].copy_from_slice(b"STAT"),
            3 => bytes[4..8].copy_from_slice(&(STATS_BYTES as u32).to_le_bytes()),
            4 => bytes[8..12].copy_from_slice(&0x501_u32.to_le_bytes()),
            5 => bytes[..4].copy_from_slice(&[0xff, 0, 0x80, 0xfe]),
            _ => unreachable!(),
        }
        bytes[0x0c..0x10].copy_from_slice(&word.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&quotient_10.to_le_bytes());
        bytes[0x14..0x18].copy_from_slice(&quotient_14.to_le_bytes());
        bytes[0xc9e] = if case == 0 { 0x80 } else { 0x7f };
        for slot in 0..13 {
            let value = predicate_words[(case + slot) % 6];
            let start = 0x11a4 + slot * 4;
            bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[0x11d8..0x11dc].copy_from_slice(&count.to_le_bytes());
        let original = bytes.clone();
        source_bytes += bytes.len();
        snapshot_bytes += original.len();
        assert!(source_bytes + snapshot_bytes <= GROUP_BYTE_BUDGET);

        let stats = LegacyStats::parse(&bytes).unwrap();
        assert_eq!(stats.raw_bytes().len(), 4572);
        assert_eq!(stats.raw_bytes().as_ptr(), bytes.as_ptr());
        let session = LegacySession::parse(&bytes);
        match case {
            0 | 1 => {
                let session = session.unwrap();
                assert_eq!(session.configuration().raw_bytes().len(), 3284);
                assert_eq!(session.event_bytes().len(), 1288);
                assert_eq!(session.event_bytes().as_ptr(), bytes[3284..].as_ptr());
                assert_eq!(session.mode_raw(), if case == 0 { -128 } else { 127 });
                assert_eq!(session.configuration().raw_bytes(), &original[..3284]);
                assert_eq!(session.event_bytes(), &original[3284..]);
                assert_eq!(session.raw_bytes(), stats.raw_bytes());
                let (configuration, tail) = GameConfigRecord::parse_prefix(&bytes).unwrap();
                assert_eq!(configuration, session.configuration());
                assert_eq!(tail, session.event_bytes());
                assert_eq!(
                    GameConfigRecord::parse(&bytes),
                    Err(GameConfigError::TrailingBytes(1288))
                );
            }
            2 | 5 => assert_eq!(
                session,
                Err(LegacySessionError::Configuration(
                    GameConfigError::WrongSignature
                ))
            ),
            3 => assert_eq!(
                session,
                Err(LegacySessionError::Configuration(
                    GameConfigError::UnsupportedLength(4572)
                ))
            ),
            4 => assert_eq!(
                session,
                Err(LegacySessionError::Configuration(
                    GameConfigError::UnsupportedLayout(0x501)
                ))
            ),
            _ => unreachable!(),
        }
        assert_eq!(stats.raw_bytes(), &original);
        assert_eq!(bytes, original);
    }
    assert_eq!(source_bytes, 27_432);
    assert_eq!(snapshot_bytes, 27_432);
}
