use super::*;
use crate::Message;
use alloc::{string::ToString, vec, vec::Vec};

const HOST: PeerId = PeerId(1);
const KARL: PeerId = PeerId(2);
const PAUL: PeerId = PeerId(3);
/// A spectator machine: no team, still a chat participant.
const VIEW: PeerId = PeerId(4);
const PEERS: [PeerId; 4] = [HOST, KARL, PAUL, VIEW];

fn machines() -> Vec<(PeerId, &'static str)> {
    vec![
        (HOST, "Host"),
        (KARL, "Karl"),
        (PAUL, "Paul"),
        (VIEW, "Viewer"),
    ]
}
fn send(line: &str, exclude: &[PeerId]) -> ChatRequest {
    match parse_input(line, &machines(), exclude).unwrap() {
        ChatInput::Send(request) => request,
        other => panic!("{other:?}"),
    }
}
fn recipients(deliveries: &[(PeerId, ChatDelivery)]) -> Vec<PeerId> {
    deliveries.iter().map(|(peer, _)| *peer).collect()
}

#[test]
fn public_action_anonymous_and_private_reach_exactly_the_intended_machines() {
    let public = route(KARL, &send("Come Get Some!", &[]), &PEERS).unwrap();
    assert_eq!(recipients(&public), vec![HOST, PAUL, VIEW]);
    assert!(public.iter().all(|(_, d)| d.kind == ChatKind::Public
        && d.from == Some(KARL)
        && d.text == "Come Get Some!"));
    let action = route(PAUL, &send("/me laughs at Paul", &[]), &PEERS).unwrap();
    assert_eq!(action[0].1.kind, ChatKind::Action);
    assert_eq!(action[0].1.text, "laughs at Paul");
    let anon = route(KARL, &send("/anon Losers!", &[]), &PEERS).unwrap();
    assert_eq!(recipients(&anon), vec![HOST, PAUL, VIEW]);
    assert!(
        anon.iter()
            .all(|(_, d)| d.from.is_none() && d.kind == ChatKind::Anonymous)
    );
    let private = route(HOST, &send("/msg Karl ha! Got you there!", &[]), &PEERS).unwrap();
    assert_eq!(recipients(&private), vec![KARL, PAUL, VIEW]);
    for (peer, delivery) in &private {
        if *peer == KARL {
            assert_eq!(delivery.kind, ChatKind::Private);
            assert_eq!(delivery.text, "ha! Got you there!");
            assert_eq!((delivery.from, delivery.to), (Some(HOST), Some(KARL)));
        } else {
            // Everyone else learns only that a private conversation happened.
            assert_eq!(delivery.kind, ChatKind::Whisper);
            assert!(delivery.text.is_empty() && delivery.from.is_none());
        }
    }
}

#[test]
fn exclusion_and_inclusion_apply_to_public_messages_only() {
    assert_eq!(
        parse_input("/ex Karl", &machines(), &[]),
        Ok(ChatInput::Exclude(Some(KARL)))
    );
    assert_eq!(
        parse_input("/ex", &machines(), &[]),
        Ok(ChatInput::Exclude(None))
    );
    assert_eq!(
        parse_input("/inc paul", &machines(), &[]),
        Ok(ChatInput::Include(Some(PAUL)))
    );
    assert_eq!(
        parse_input("/inc", &machines(), &[]),
        Ok(ChatInput::Include(None))
    );
    let routed = route(HOST, &send("hello", &[PAUL, KARL]), &PEERS).unwrap();
    assert_eq!(recipients(&routed), vec![VIEW]);
    let anon = route(HOST, &send("/anon boo", &[VIEW]), &PEERS).unwrap();
    assert_eq!(recipients(&anon), vec![KARL, PAUL]);
    // A private message ignores the public exclusion list.
    let private = route(HOST, &send("/msg Paul psst", &[PAUL]), &PEERS).unwrap();
    assert_eq!(
        private.iter().find(|(p, _)| *p == PAUL).unwrap().1.kind,
        ChatKind::Private
    );
    assert_eq!(CHAT_OK, "*** OK ***");
}

#[test]
fn malformed_commands_report_the_original_feedback() {
    let m = machines();
    assert_eq!(
        parse_input("/shout hi", &m, &[]).unwrap_err().to_string(),
        "unknown command"
    );
    assert_eq!(
        parse_input("/msg Nobody hi", &m, &[])
            .unwrap_err()
            .to_string(),
        "unknown machine 'Nobody'"
    );
    assert_eq!(
        parse_input("/msg", &m, &[]).unwrap_err().to_string(),
        "no machine specified"
    );
    assert_eq!(
        parse_input("/msg Karl", &m, &[]).unwrap_err().to_string(),
        "no message specified"
    );
    assert_eq!(
        parse_input("/anon   ", &m, &[]).unwrap_err().to_string(),
        "no message specified"
    );
    assert_eq!(parse_input("", &m, &[]).unwrap_err(), ChatError::NoMessage);
    assert_eq!(
        parse_input("/ex Ghost", &m, &[]).unwrap_err(),
        ChatError::UnknownMachine("Ghost".into())
    );
    let long = "x".repeat(MAX_CHAT_TEXT + 1);
    assert_eq!(parse_input(&long, &m, &[]).unwrap_err(), ChatError::Invalid);
    assert_eq!(
        parse_input("bell\u{7}", &m, &[]).unwrap_err(),
        ChatError::Invalid
    );
}

#[test]
fn routing_rejects_spoofed_unknown_or_self_recipients() {
    let request = send("/msg Karl hi", &[]);
    assert_eq!(
        route(KARL, &request, &PEERS),
        Err(Error::UnauthenticatedPeer)
    );
    assert_eq!(
        route(PeerId(9), &send("hi", &[]), &PEERS),
        Err(Error::UnauthenticatedPeer)
    );
    let mut gone = request.clone();
    gone.to = Some(PeerId(9));
    assert_eq!(route(HOST, &gone, &PEERS), Err(Error::UnauthenticatedPeer));
    let mut whisper = request;
    whisper.kind = ChatKind::Whisper;
    assert_eq!(route(HOST, &whisper, &PEERS), Err(Error::Bounds));
}

#[test]
fn chat_wire_rejects_malformed_oversized_and_encoding_invalid_messages() {
    let request = send("/msg Karl ünïcode ok", &[]);
    let bytes = Message::ChatRequest(request.clone()).encode().unwrap();
    assert_eq!(
        Message::decode(&bytes).unwrap(),
        Message::ChatRequest(request)
    );
    for end in 0..bytes.len() {
        assert!(Message::decode(&bytes[..end]).is_err());
    }
    let delivery = route(HOST, &send("/anon hi", &[]), &PEERS)
        .unwrap()
        .remove(0)
        .1;
    let bytes = Message::Chat(delivery.clone()).encode().unwrap();
    assert_eq!(Message::decode(&bytes).unwrap(), Message::Chat(delivery));
    // Invalid UTF-8 inside an otherwise well-framed message.
    let mut bad = Message::ChatRequest(send("abcd", &[])).encode().unwrap();
    let n = bad.len();
    bad[n - 2] = 0xff;
    assert_eq!(Message::decode(&bad), Err(Error::Bounds));
    // A declared length beyond the text bound.
    let mut long = Message::ChatRequest(send("abcd", &[])).encode().unwrap();
    let n = long.len();
    long[n - 6..n - 4].copy_from_slice(&((MAX_CHAT_TEXT + 1) as u16).to_le_bytes());
    assert!(Message::decode(&long).is_err());
    // Control characters, empty text and impossible shapes reject whole.
    let mut shaped = send("abcd", &[]);
    shaped.text = "a\u{1b}[2J".into();
    assert!(Message::ChatRequest(shaped).encode().is_err());
    let whisper = ChatDelivery {
        kind: ChatKind::Whisper,
        from: Some(HOST),
        to: None,
        text: String::new(),
    };
    assert!(Message::Chat(whisper).encode().is_err());
    let anon = ChatDelivery {
        kind: ChatKind::Anonymous,
        from: Some(HOST),
        to: None,
        text: "hidden".into(),
    };
    assert!(
        Message::Chat(anon).encode().is_err(),
        "an anonymous sender is never sent"
    );
}

#[test]
fn lines_use_the_original_formats_and_colour_roles() {
    let name = |peer: PeerId| match peer.0 {
        1 => "Host".to_string(),
        2 => "Karl".to_string(),
        _ => "?".to_string(),
    };
    let line = |kind, from, to, text: &str| {
        format_line(
            &ChatDelivery {
                kind,
                from,
                to,
                text: text.into(),
            },
            name,
        )
    };
    assert_eq!(
        line(ChatKind::Public, Some(KARL), None, "hi"),
        ("Karl: hi".into(), ChatColour::Normal)
    );
    assert_eq!(
        line(ChatKind::Action, Some(KARL), None, "waves"),
        ("Karl waves".into(), ChatColour::Action)
    );
    assert_eq!(
        line(ChatKind::Anonymous, None, None, "boo"),
        ("[boo]".into(), ChatColour::Anonymous)
    );
    assert_eq!(
        line(ChatKind::Private, Some(HOST), Some(KARL), "psst"),
        ("Host: psst".into(), ChatColour::Private)
    );
    assert_eq!(
        line(ChatKind::Whisper, None, None, ""),
        ("*Whisper*".into(), ChatColour::Whisper)
    );
}

/// Synthetic list in the original storage form: every byte above space +0x11.
fn filter_file(lines: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in lines {
        out.extend(line.bytes().map(|b| if b > 0x20 { b + 0x11 } else { b }));
        out.extend_from_slice(b"\r\n");
    }
    out
}

#[test]
fn language_filter_stars_partial_matches_and_replaces_whole_words_in_place() {
    let filter =
        LanguageFilter::parse(&filter_file(&["blorp p grape", "zonk f nice", "spam f ok"]))
            .unwrap();
    assert!(!filter.is_empty());
    // Partial: anywhere, every matched character starred, length preserved.
    assert_eq!(filter.apply("Karl: BLORPing blorp"), "Karl: *****ing *****");
    // Look-alike characters normalise before matching (0 -> o, | -> l).
    assert_eq!(filter.apply("b|0rp!"), "*****!");
    // Whole word: replaced and padded to the same length; inside a word, kept.
    assert_eq!(filter.apply("you zonk"), "you nice");
    assert_eq!(filter.apply("zonked zonk."), "zonked zonk.");
    assert_eq!(filter.apply("spam it"), "ok   it");
    // Non-ASCII text passes through untouched; positions stay aligned.
    assert_eq!(filter.apply("ünï blorp"), "ünï *****");
    assert_eq!(filter.apply("clean text"), "clean text");
}

#[test]
fn malformed_or_oversized_filter_lists_are_rejected() {
    assert!(LanguageFilter::parse(&filter_file(&["word x other"])).is_err());
    assert!(LanguageFilter::parse(&filter_file(&["word p"])).is_err());
    assert!(LanguageFilter::parse(&filter_file(&[&"w".repeat(30)])).is_err());
    assert!(LanguageFilter::parse(&vec![b'a'; 64 * 1024 + 1]).is_err());
    assert_eq!(
        LanguageFilter::parse(b"").unwrap(),
        LanguageFilter::default()
    );
    assert_eq!(LanguageFilter::default().apply("anything"), "anything");
}
