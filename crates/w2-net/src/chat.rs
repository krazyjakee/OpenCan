//! Session chat (#93, #147): the original Worms 2 chat semantics carried by
//! authenticated modern peers.
//!
//! Recovered from the pinned `worms2.exe` and the printed manual: public lines, `/me` actions, `/anon` messages,
//! `/msg <machine>` private messages that everyone else only sees as
//! "*Whisper*", and `/ex`/`/inc` public-message exclusion. The host routes
//! every message, so a private line never reaches an unintended machine and
//! an anonymous sender is hidden from every recipient. Chat is presentation
//! data: it never enters lockstep frames, ticks or the canonical state.
use crate::{Error, MAX_PEERS, PeerId};
use alloc::{string::String, vec::Vec};

/// Bytes of UTF-8 text in one chat line (the lobby's existing bound).
pub const MAX_CHAT_TEXT: usize = 240;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChatKind {
    Public,
    /// `/me <action>`: shown as "name action".
    Action,
    /// `/anon <message>`: the sender is hidden from every recipient.
    Anonymous,
    /// `/msg <machine> <message>`: only the recipient sees the text.
    Private,
    /// What every other machine sees of a private message: no text, no sender.
    Whisper,
}
impl ChatKind {
    fn code(self) -> u8 {
        match self {
            Self::Public => 0,
            Self::Action => 1,
            Self::Anonymous => 2,
            Self::Private => 3,
            Self::Whisper => 4,
        }
    }
    fn from_code(code: u8) -> Result<Self, Error> {
        Ok(match code {
            0 => Self::Public,
            1 => Self::Action,
            2 => Self::Anonymous,
            3 => Self::Private,
            4 => Self::Whisper,
            _ => return Err(Error::Bounds),
        })
    }
}

/// A participant's message, sent to the host only.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatRequest {
    pub kind: ChatKind,
    /// The recipient of a private message; absent otherwise.
    pub to: Option<PeerId>,
    /// Machines this sender excluded from public messages (`/ex`).
    pub exclude: Vec<PeerId>,
    pub text: String,
}
/// What one recipient receives from the host.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatDelivery {
    pub kind: ChatKind,
    /// Absent for anonymous messages and whisper notices.
    pub from: Option<PeerId>,
    pub to: Option<PeerId>,
    /// Empty for a whisper notice.
    pub text: String,
}

/// Bounded, printable, non-empty text; anything else is rejected whole.
pub fn check_text(text: &str) -> Result<(), Error> {
    if text.len() > MAX_CHAT_TEXT {
        return Err(Error::Bounds);
    }
    if text.trim().is_empty() || text.chars().any(char::is_control) {
        return Err(Error::Bounds);
    }
    Ok(())
}
impl ChatRequest {
    pub fn validate(&self) -> Result<(), Error> {
        check_text(&self.text)?;
        let private = self.kind == ChatKind::Private;
        if self.kind == ChatKind::Whisper
            || private != self.to.is_some()
            || self.exclude.len() > MAX_PEERS
            || self.exclude.windows(2).any(|p| p[0] >= p[1])
            || self.to.is_some_and(|p| p.0 == 0)
            || self.exclude.iter().any(|p| p.0 == 0)
        {
            return Err(Error::Bounds);
        }
        Ok(())
    }
}
impl ChatDelivery {
    pub fn validate(&self) -> Result<(), Error> {
        match self.kind {
            ChatKind::Whisper => {
                if !self.text.is_empty() || self.from.is_some() || self.to.is_some() {
                    return Err(Error::Bounds);
                }
                return Ok(());
            }
            ChatKind::Anonymous if self.from.is_some() => return Err(Error::Bounds),
            ChatKind::Public | ChatKind::Action if self.from.is_none() => {
                return Err(Error::Bounds);
            }
            ChatKind::Private if self.from.is_none() || self.to.is_none() => {
                return Err(Error::Bounds);
            }
            _ => {}
        }
        if self.kind != ChatKind::Private && self.to.is_some() {
            return Err(Error::Bounds);
        }
        check_text(&self.text)
    }
}

/// Host routing: the exact deliveries for one authenticated sender.
/// `peers` is every connected session participant, spectators included.
pub fn route(
    sender: PeerId,
    request: &ChatRequest,
    peers: &[PeerId],
) -> Result<Vec<(PeerId, ChatDelivery)>, Error> {
    request.validate()?;
    if !peers.contains(&sender) {
        return Err(Error::UnauthenticatedPeer);
    }
    let others = peers.iter().copied().filter(|peer| *peer != sender);
    let mut out = Vec::new();
    match request.kind {
        ChatKind::Private => {
            let to = request.to.expect("validated recipient");
            if to == sender || !peers.contains(&to) {
                return Err(Error::UnauthenticatedPeer);
            }
            for peer in others {
                let delivery = if peer == to {
                    ChatDelivery {
                        kind: ChatKind::Private,
                        from: Some(sender),
                        to: Some(to),
                        text: request.text.clone(),
                    }
                } else {
                    ChatDelivery {
                        kind: ChatKind::Whisper,
                        from: None,
                        to: None,
                        text: String::new(),
                    }
                };
                out.push((peer, delivery));
            }
        }
        kind => {
            for peer in others.filter(|peer| !request.exclude.contains(peer)) {
                out.push((
                    peer,
                    ChatDelivery {
                        kind,
                        from: (kind != ChatKind::Anonymous).then_some(sender),
                        to: None,
                        text: request.text.clone(),
                    },
                ));
            }
        }
    }
    Ok(out)
}

/// Result of one typed chat line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChatInput {
    Send(ChatRequest),
    /// `/ex [machine]`: exclude one machine, or every machine.
    Exclude(Option<PeerId>),
    /// `/inc [machine]`: include one machine again, or every machine.
    Include(Option<PeerId>),
}
/// The original parser's feedback texts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChatError {
    UnknownCommand,
    UnknownMachine(String),
    NoMessage,
    NoMachine,
    Invalid,
}
impl core::fmt::Display for ChatError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownCommand => f.write_str("unknown command"),
            Self::UnknownMachine(name) => write!(f, "unknown machine '{name}'"),
            Self::NoMessage => f.write_str("no message specified"),
            Self::NoMachine => f.write_str("no machine specified"),
            Self::Invalid => f.write_str("the message is too long or contains invalid characters"),
        }
    }
}
/// The original acknowledgement shown after `/ex` or `/inc`.
pub const CHAT_OK: &str = "*** OK ***";

/// Parse a typed line. `machines` are the other participants' names
/// (no spaces, as the original strips them); `exclude` is the sender's set.
pub fn parse_input(
    line: &str,
    machines: &[(PeerId, &str)],
    exclude: &[PeerId],
) -> Result<ChatInput, ChatError> {
    let line = line.trim_end();
    let machine = |name: &str| -> Result<PeerId, ChatError> {
        machines
            .iter()
            .find(|(_, candidate)| candidate.eq_ignore_ascii_case(name))
            .map(|(peer, _)| *peer)
            .ok_or_else(|| ChatError::UnknownMachine(name.into()))
    };
    let request = |kind, to, text: &str| -> Result<ChatInput, ChatError> {
        if text.trim().is_empty() {
            return Err(ChatError::NoMessage);
        }
        check_text(text).map_err(|_| ChatError::Invalid)?;
        let mut exclude: Vec<PeerId> = if kind == ChatKind::Private {
            Vec::new()
        } else {
            exclude.to_vec()
        };
        exclude.sort();
        exclude.dedup();
        Ok(ChatInput::Send(ChatRequest {
            kind,
            to,
            exclude,
            text: text.into(),
        }))
    };
    let Some(command) = line.strip_prefix('/') else {
        return request(ChatKind::Public, None, line);
    };
    let (word, rest) = command.split_once(' ').unwrap_or((command, ""));
    let rest = rest.trim_start();
    match word.to_ascii_lowercase().as_str() {
        "anon" => request(ChatKind::Anonymous, None, rest),
        "me" => request(ChatKind::Action, None, rest),
        "msg" => {
            let (name, text) = rest.split_once(' ').unwrap_or((rest, ""));
            if name.is_empty() {
                return Err(ChatError::NoMachine);
            }
            let to = machine(name)?;
            request(ChatKind::Private, Some(to), text.trim_start())
        }
        "ex" if rest.is_empty() => Ok(ChatInput::Exclude(None)),
        "ex" => Ok(ChatInput::Exclude(Some(machine(rest)?))),
        "inc" if rest.is_empty() => Ok(ChatInput::Include(None)),
        "inc" => Ok(ChatInput::Include(Some(machine(rest)?))),
        _ => Err(ChatError::UnknownCommand),
    }
}

/// Colour role of a displayed line (original medwht/medgrn/medyel/medblu
/// font roles; the manual names green actions, yellow anonymous and blue
/// private messages).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChatColour {
    Normal,
    Action,
    Anonymous,
    Private,
    Whisper,
}
/// The original display formats: `%s: %s`, `%s %s`, `[%s]` and `*Whisper*`.
pub fn format_line(
    delivery: &ChatDelivery,
    name: impl Fn(PeerId) -> String,
) -> (String, ChatColour) {
    let sender = || delivery.from.map(&name).unwrap_or_default();
    match delivery.kind {
        ChatKind::Public => (
            alloc::format!("{}: {}", sender(), delivery.text),
            ChatColour::Normal,
        ),
        ChatKind::Action => (
            alloc::format!("{} {}", sender(), delivery.text),
            ChatColour::Action,
        ),
        ChatKind::Anonymous => (alloc::format!("[{}]", delivery.text), ChatColour::Anonymous),
        ChatKind::Private => (
            alloc::format!("{}: {}", sender(), delivery.text),
            ChatColour::Private,
        ),
        ChatKind::Whisper => ("*Whisper*".into(), ChatColour::Whisper),
    }
}

pub(crate) fn write_request(w: &mut crate::codec::Writer, r: &ChatRequest) {
    w.byte(r.kind.code());
    w.word(r.to.map_or(0, |p| p.0));
    w.byte(r.exclude.len() as u8);
    for peer in &r.exclude {
        w.word(peer.0);
    }
    w.short(r.text.len() as u16);
    w.bytes(r.text.as_bytes());
}
pub(crate) fn read_request(r: &mut crate::codec::Reader<'_>) -> Result<ChatRequest, Error> {
    let kind = ChatKind::from_code(r.byte()?)?;
    let to = match r.word()? {
        0 => None,
        peer => Some(PeerId(peer)),
    };
    let n = r.count(MAX_PEERS)?;
    let mut exclude = Vec::with_capacity(n);
    for _ in 0..n {
        exclude.push(PeerId(r.word()?));
    }
    let text = read_text(r)?;
    let request = ChatRequest {
        kind,
        to,
        exclude,
        text,
    };
    request.validate()?;
    Ok(request)
}
pub(crate) fn write_delivery(w: &mut crate::codec::Writer, d: &ChatDelivery) {
    w.byte(d.kind.code());
    w.word(d.from.map_or(0, |p| p.0));
    w.word(d.to.map_or(0, |p| p.0));
    w.short(d.text.len() as u16);
    w.bytes(d.text.as_bytes());
}
pub(crate) fn read_delivery(r: &mut crate::codec::Reader<'_>) -> Result<ChatDelivery, Error> {
    let kind = ChatKind::from_code(r.byte()?)?;
    let peer = |id| (id != 0).then_some(PeerId(id));
    let from = peer(r.word()?);
    let to = peer(r.word()?);
    let text = read_text(r)?;
    let delivery = ChatDelivery {
        kind,
        from,
        to,
        text,
    };
    delivery.validate()?;
    Ok(delivery)
}
fn read_text(r: &mut crate::codec::Reader<'_>) -> Result<String, Error> {
    let n = usize::from(r.short()?);
    if n > MAX_CHAT_TEXT {
        return Err(Error::Bounds);
    }
    let bytes = r.take(n)?;
    // Encoding-invalid text is rejected whole, never repaired or truncated.
    core::str::from_utf8(bytes)
        .map(String::from)
        .map_err(|_| Error::Bounds)
}

/// The v1.01 incoming-language filter, rebuilt from the installation's own
/// `data\filter.ftr` (never shipped).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LanguageFilter {
    entries: Vec<FilterEntry>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct FilterEntry {
    pattern: Vec<u8>,
    /// `f`: whole word replaced; `p`: every occurrence starred out.
    whole_word: bool,
    replacement: Vec<u8>,
}
/// Limits of the original loader: 100-byte lines and 30-byte fields.
const MAX_FILTER_FILE: usize = 64 * 1024;
const MAX_FILTER_ENTRIES: usize = 1024;
const MAX_FILTER_FIELD: usize = 29;
/// 0x405340: characters normalised before matching.
const LOOKALIKE: &[u8; 20] = b"013456789@[]()|<!${}";
const NORMAL: &[u8; 20] = b"olbasbtbgalllllclsll";

impl LanguageFilter {
    /// 0x405200: every byte above space is stored plus 0x11; each line is
    /// `pattern mode replacement`, mode `p` (partial) or `f` (full word).
    pub fn parse(file: &[u8]) -> Result<Self, Error> {
        if file.len() > MAX_FILTER_FILE {
            return Err(Error::Bounds);
        }
        let mut entries = Vec::new();
        for line in file.split(|b| *b == b'\n') {
            let line: Vec<u8> = line
                .iter()
                .filter(|b| **b != b'\r')
                .map(|b| if *b > 0x20 { b.wrapping_sub(0x11) } else { *b })
                .collect();
            let fields: Vec<&[u8]> = line
                .split(|b| *b == b' ')
                .filter(|field| !field.is_empty())
                .collect();
            if fields.is_empty() {
                continue;
            }
            let [pattern, mode, replacement] = fields[..] else {
                return Err(Error::Bounds);
            };
            if pattern.len() > MAX_FILTER_FIELD
                || replacement.len() > MAX_FILTER_FIELD
                || mode.len() != 1
                || !matches!(mode[0], b'p' | b'f')
                || entries.len() == MAX_FILTER_ENTRIES
            {
                return Err(Error::Bounds);
            }
            entries.push(FilterEntry {
                pattern: pattern.to_ascii_lowercase(),
                whole_word: mode[0] == b'f',
                replacement: replacement.to_vec(),
            });
        }
        Ok(Self { entries })
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// Filter one incoming display line. Character positions are preserved:
    /// a partial match is starred out and a whole word is overwritten by its
    /// replacement padded with spaces, as the original does in place.
    pub fn apply(&self, line: &str) -> String {
        // The original works on 8-bit text; only single-byte characters take
        // part in matching here, wider characters are kept as they are.
        let mut chars: Vec<char> = line.chars().collect();
        let mut work: Vec<u8> = chars
            .iter()
            .map(|c| {
                let byte = if c.is_ascii() { *c as u8 } else { 0 };
                let byte = byte.to_ascii_lowercase();
                LOOKALIKE
                    .iter()
                    .position(|l| *l == byte)
                    .map_or(byte, |i| NORMAL[i])
            })
            .collect();
        for entry in &self.entries {
            let n = entry.pattern.len();
            if n == 0 || n > work.len() {
                continue;
            }
            let mut at = 0;
            while at + n <= work.len() {
                if work[at..at + n] != entry.pattern[..] {
                    at += 1;
                    continue;
                }
                if entry.whole_word {
                    let before = at == 0 || work[at - 1] == b' ';
                    let after = at + n == work.len() || work[at + n] == b' ';
                    if !(before && after) {
                        at += 1;
                        continue;
                    }
                    for i in 0..n {
                        let byte = entry.replacement.get(i).copied().unwrap_or(b' ');
                        work[at + i] = byte;
                        chars[at + i] = char::from(byte);
                    }
                } else {
                    for i in 0..n {
                        work[at + i] = b'*';
                        chars[at + i] = '*';
                    }
                }
                at += n;
            }
        }
        chars.into_iter().collect()
    }
}

#[cfg(test)]
mod tests;
