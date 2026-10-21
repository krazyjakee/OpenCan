//! One participant's chat box: typed commands, shown lines, the
//! original F-key machine shortcuts, public-message exclusions and the
//! optional incoming-language filter. Routing is the host's job
//! ([`w2_net::chat::route`]); nothing here touches the match simulation.
use std::collections::VecDeque;
use w2_net::PeerId;
use w2_net::chat::{
    CHAT_OK, ChatColour, ChatDelivery, ChatError, ChatInput, ChatKind, ChatRequest, LanguageFilter,
    format_line, parse_input,
};

/// Lines kept for display, matching the lobby's history bound.
pub const CHAT_LINES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLine {
    pub text: String,
    pub colour: ChatColour,
    /// This machine's own line: shown as typed, never filtered.
    pub own: bool,
    /// The same line in the frontend lobby's style.
    pub lobby: String,
}

/// frontend.exe 0x4510db: `%c%s%c %s`, the sender in square brackets, or in
/// angle brackets for this machine's own lines. A line with no sender (an
/// anonymous message or a notice) is shown as its text alone.
fn lobby_line(sender: Option<String>, own: bool, text: &str) -> String {
    match sender {
        Some(name) if own => format!("<{name}> {text}"),
        Some(name) => format!("[{name}] {text}"),
        None => text.to_owned(),
    }
}

/// What a typed line asks the caller to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    /// Send this to the host (a host routes it itself).
    Request(ChatRequest),
    /// Purely local feedback, such as `*** OK ***` after `/ex`.
    Local,
}

#[derive(Clone, Debug, Default)]
pub struct ChatBox {
    local: Option<PeerId>,
    names: Vec<(PeerId, String)>,
    exclude: Vec<PeerId>,
    lines: VecDeque<ChatLine>,
    revision: u64,
    filter: Option<LanguageFilter>,
    filter_enabled: bool,
}

/// The installation's own incoming-chat word list, read through the asset
/// source; a missing or unreadable list leaves lines unfiltered.
pub fn load_filter(source: &dyn w2_assets::AssetSource) -> Option<LanguageFilter> {
    let data = source.read("Data/Filter.FTR").ok()?;
    LanguageFilter::parse(&data.bytes).ok()
}

/// The original lobby strips every space from a player name.
pub fn machine_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace()).collect()
}

impl ChatBox {
    pub fn new(local: PeerId) -> Self {
        Self {
            local: Some(local),
            ..Self::default()
        }
    }
    /// A joiner learns its own identity when the host admits it.
    pub fn set_local(&mut self, local: PeerId) {
        self.local = Some(local);
    }
    /// Every participant's display name, this machine included.
    pub fn set_names(&mut self, names: impl IntoIterator<Item = (PeerId, String)>) {
        self.names = names
            .into_iter()
            .map(|(peer, name)| (peer, machine_name(&name)))
            .collect();
        self.names.sort_by_key(|(peer, _)| *peer);
        self.names.dedup_by_key(|(peer, _)| *peer);
        let known: Vec<PeerId> = self.names.iter().map(|(p, _)| *p).collect();
        self.exclude.retain(|peer| known.contains(peer));
    }
    /// The v1.01 Video option and the installation's own filter list.
    pub fn set_filter(&mut self, filter: Option<LanguageFilter>, enabled: bool) {
        self.filter = filter;
        self.filter_enabled = enabled;
    }
    pub fn lines(&self) -> impl Iterator<Item = &ChatLine> {
        self.lines.iter()
    }
    /// Advances for every appended line, including after the bounded history fills.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn excluded(&self) -> &[PeerId] {
        &self.exclude
    }
    fn name(&self, peer: PeerId) -> String {
        self.names
            .iter()
            .find(|(p, _)| *p == peer)
            .map_or_else(|| format!("Player{}", peer.0), |(_, name)| name.clone())
    }
    /// Other machines, in the stable order the F-key shortcuts use.
    pub fn machines(&self) -> Vec<(PeerId, String)> {
        self.names
            .iter()
            .filter(|(peer, _)| Some(*peer) != self.local)
            .cloned()
            .collect()
    }
    /// The F-key labels shown beside the chat box: `F1: Karl`, …
    pub fn shortcut_labels(&self) -> Vec<String> {
        self.machines()
            .iter()
            .enumerate()
            .map(|(i, (_, name))| format!("F{}: {name}", i + 1))
            .collect()
    }
    /// F-key n (1-based): the prefilled private-message line `/msg Name `.
    pub fn shortcut(&self, key: usize) -> Option<String> {
        let (_, name) = self.machines().into_iter().nth(key.checked_sub(1)?)?;
        Some(format!("/msg {name} "))
    }
    /// Ctrl+F-key n: toggle that machine's exclusion from public messages.
    pub fn toggle_shortcut(&mut self, key: usize) -> Option<bool> {
        let (peer, _) = self.machines().into_iter().nth(key.checked_sub(1)?)?;
        let excluded = if let Some(i) = self.exclude.iter().position(|p| *p == peer) {
            self.exclude.remove(i);
            false
        } else {
            self.exclude.push(peer);
            self.exclude.sort();
            true
        };
        Some(excluded)
    }
    fn push(&mut self, line: ChatLine) {
        self.revision = self.revision.saturating_add(1);
        if self.lines.len() == CHAT_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
    /// Interpret a typed line. Errors are shown locally with the original
    /// feedback and nothing is sent.
    pub fn compose(&mut self, line: &str) -> Result<Outgoing, ChatError> {
        let machines = self.machines();
        let named: Vec<(PeerId, &str)> = machines.iter().map(|(p, n)| (*p, n.as_str())).collect();
        let input = parse_input(line, &named, &self.exclude);
        let input = match input {
            Ok(input) => input,
            Err(error) => {
                self.push(ChatLine {
                    text: error.to_string(),
                    colour: ChatColour::Normal,
                    own: true,
                    lobby: error.to_string(),
                });
                return Err(error);
            }
        };
        match input {
            ChatInput::Exclude(peer) => {
                match peer {
                    Some(peer) if !self.exclude.contains(&peer) => self.exclude.push(peer),
                    Some(_) => {}
                    None => self.exclude = machines.iter().map(|(p, _)| *p).collect(),
                }
                self.exclude.sort();
            }
            ChatInput::Include(peer) => match peer {
                Some(peer) => self.exclude.retain(|p| *p != peer),
                None => self.exclude.clear(),
            },
            ChatInput::Send(request) => {
                let local = self.local.unwrap_or(PeerId(0));
                let shown = ChatDelivery {
                    kind: request.kind,
                    from: (request.kind != ChatKind::Anonymous).then_some(local),
                    to: request.to,
                    text: request.text.clone(),
                };
                let (text, colour) = format_line(&shown, |peer| self.name(peer));
                let lobby = lobby_line(shown.from.map(|peer| self.name(peer)), true, &shown.text);
                self.push(ChatLine {
                    text,
                    colour,
                    own: true,
                    lobby,
                });
                return Ok(Outgoing::Request(request));
            }
        }
        self.push(ChatLine {
            text: CHAT_OK.into(),
            colour: ChatColour::Normal,
            own: true,
            lobby: CHAT_OK.into(),
        });
        Ok(Outgoing::Local)
    }
    /// Show a delivery from the host, filtered when the option is on.
    pub fn receive(&mut self, delivery: &ChatDelivery) -> ChatLine {
        let (mut text, colour) = format_line(delivery, |peer| self.name(peer));
        let mut lobby = lobby_line(
            delivery.from.map(|peer| self.name(peer)),
            false,
            &delivery.text,
        );
        if self.filter_enabled
            && let Some(filter) = &self.filter
        {
            text = filter.apply(&text);
            lobby = filter.apply(&lobby);
        }
        let line = ChatLine {
            text,
            colour,
            own: false,
            lobby,
        };
        self.push(line.clone());
        line
    }
}

/// The original in-match chat editor (45d650, built at 441343) holds at most
/// 70 narrow bytes; insert (45d770) refuses a character once it is full.
pub const CHAT_DRAFT_BYTES: usize = 70;

/// A typed character is admitted only as one Windows-1252 byte. The
/// original also requires a chat-font glyph (443f21); the port's chat font
/// draws every printable Windows-1252 character, so control characters are
/// the only other refusal.
pub fn chat_draft_char_admitted(character: char) -> bool {
    !character.is_control()
        && w2_formats::legacy_text::encode_windows1252(character.encode_utf8(&mut [0; 4]))
            .is_ok_and(|bytes| bytes.len() == 1)
}

/// The draft the original editor would hold after these characters: refused
/// characters are skipped silently and nothing past 70 bytes is inserted.
pub fn admit_chat_draft(text: &str) -> String {
    text.chars()
        .filter(|character| chat_draft_char_admitted(*character))
        .take(CHAT_DRAFT_BYTES)
        .collect()
}

/// One chat-editor input observed during a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatEditKey {
    Typed,
    Backspace,
    Return,
    /// An F-key `/msg Name ` prefill.
    Prefill,
    Left,
    Right,
    Delete,
    Home,
    End,
}

/// The editor's two key sounds, played through the world sound service at
/// priority 8 with unity words; 0x20000 keeps them out of master gain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatEditorCue {
    KeyClick,
    KeyErase,
}

impl ChatEditorCue {
    pub const fn words(self) -> [u32; 5] {
        let effect = match self {
            Self::KeyClick => 0x20050,
            Self::KeyErase => 0x20051,
        };
        [effect, 8, 0x10000, 0x10000, 0]
    }
}

/// 443ea0 plays at most one cue per frame, and the last write wins:
/// 1. queued characters in order: an inserted character or Return clicks;
///    a Backspace that removed a character erases;
/// 2. an F-key prefill clicks;
/// 3. Left, Right, Delete, Home and End, in that fixed order, set the flag
///    before calling the editor, so they sound even when nothing moves.
///
/// `inserted` and `erased` report whether the draft actually gained or lost a
/// character; a full buffer, a refused character or a Backspace at the start
/// stays silent.
pub fn chat_editor_cue(
    keys: &[ChatEditKey],
    inserted: bool,
    erased: bool,
) -> Option<ChatEditorCue> {
    use ChatEditKey::*;
    use ChatEditorCue::*;
    let mut cue = None;
    for key in keys {
        match key {
            Typed if inserted => cue = Some(KeyClick),
            Backspace if erased => cue = Some(KeyErase),
            Return => cue = Some(KeyClick),
            _ => {}
        }
    }
    if keys.contains(&Prefill) {
        cue = Some(KeyClick);
    }
    for (key, value) in [
        (Left, KeyClick),
        (Right, KeyClick),
        (Delete, KeyErase),
        (Home, KeyClick),
        (End, KeyClick),
    ] {
        if keys.contains(&key) {
            cue = Some(value);
        }
    }
    cue
}
