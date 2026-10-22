//! nohub lobby discovery over its line-based trimsock protocol.
//!
//! One TCP connection is one nohub session. A host keeps its connection open
//! while its game is listed; nohub removes every lobby of a session when that
//! connection closes, so a lost host also disappears from the listing.
//! Listings carry only the public join address, a display name and the
//! protocol/rules versions — never credentials, reconnect tokens or assets.
//!
//! Calls block for at most the connect/request deadlines; the desktop runs
//! them off the UI thread.
use std::{
    fmt,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    time::Duration,
};

/// The nohub game identifier configured for Worms 2 lobbies.
pub const NOHUB_GAME: &str = "worms2";
pub const CONNECT_DEADLINE: Duration = Duration::from_millis(3000);
pub const REQUEST_DEADLINE: Duration = Duration::from_millis(5000);
/// nohub's default command buffer; longer lines are rejected before sending.
pub const MAX_LINE_BYTES: usize = 8192;
/// Upper bound on listed lobbies retained from one response.
pub const MAX_LISTED: usize = 256;
/// Listed game and host names are cut to this many characters.
pub const MAX_LISTED_NAME: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoveryError {
    /// The service could not be reached or stopped answering in time.
    Unavailable(String),
    /// nohub answered with an error, e.g. a locked or missing lobby.
    Refused { kind: String, message: String },
    /// The reply did not follow the protocol.
    Malformed(String),
    /// The request itself was invalid (too long, bad characters).
    Invalid(String),
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(detail) => {
                write!(f, "the lobby service is unavailable: {detail}")
            }
            Self::Refused { message, .. } => write!(f, "the lobby service refused: {message}"),
            Self::Malformed(detail) => {
                write!(f, "the lobby service sent an unexpected reply: {detail}")
            }
            Self::Invalid(detail) => write!(f, "invalid lobby request: {detail}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Request,
    Success,
    Error,
    Stream,
    Simple,
}

/// One parsed trimsock line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub kind: Kind,
    pub id: String,
    pub params: Vec<String>,
    pub pairs: Vec<(String, String)>,
}

impl Line {
    pub fn request(name: &str, id: &str) -> Self {
        Self {
            name: name.into(),
            kind: Kind::Request,
            id: id.into(),
            params: Vec::new(),
            pairs: Vec::new(),
        }
    }

    pub fn param(mut self, value: impl Into<String>) -> Self {
        self.params.push(value.into());
        self
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// Serialize without the terminating newline.
    pub fn encode(&self) -> Result<String, DiscoveryError> {
        if self
            .name
            .contains(['?', '.', '!', '|', ' ', '\n', '\r', '='])
        {
            return Err(DiscoveryError::Invalid(format!(
                "command name {:?}",
                self.name
            )));
        }
        let separator = match self.kind {
            Kind::Request => "?",
            Kind::Success => ".",
            Kind::Error => "!",
            Kind::Stream => "|",
            Kind::Simple => "",
        };
        let mut line = format!("{}{}{}", self.name, separator, self.id);
        let mut tokens = Vec::new();
        for param in &self.params {
            if param.is_empty() || param.contains('=') {
                return Err(DiscoveryError::Invalid(format!("parameter {param:?}")));
            }
            tokens.push(quote(param));
        }
        for (key, value) in &self.pairs {
            if key.is_empty() || value.is_empty() || key.contains(['=', ' ']) {
                return Err(DiscoveryError::Invalid(format!("pair {key:?}={value:?}")));
            }
            tokens.push(format!("{key}={}", quote(value)));
        }
        if !tokens.is_empty() {
            line.push(' ');
            line.push_str(&tokens.join(" "));
        }
        if line.len() + 1 > MAX_LINE_BYTES {
            return Err(DiscoveryError::Invalid(format!(
                "a {}-byte command exceeds the service limit",
                line.len() + 1
            )));
        }
        Ok(line)
    }

    /// Parse one line without its terminating newline.
    pub fn parse(text: &str) -> Result<Self, DiscoveryError> {
        let (head, data) = text.split_once(' ').unwrap_or((text, ""));
        let (name, kind, id) = match head.find(['?', '.', '!', '|']) {
            Some(at) => {
                let kind = match head.as_bytes()[at] {
                    b'?' => Kind::Request,
                    b'.' => Kind::Success,
                    b'!' => Kind::Error,
                    _ => Kind::Stream,
                };
                (&head[..at], kind, &head[at + 1..])
            }
            None => (head, Kind::Simple, ""),
        };
        let mut line = Self {
            name: name.into(),
            kind,
            id: id.into(),
            params: Vec::new(),
            pairs: Vec::new(),
        };
        for token in tokens(data)? {
            match token.split_once('=') {
                Some((key, value)) if !key.is_empty() => {
                    line.pairs.push((key.into(), value.into()));
                }
                _ => line.params.push(token),
            }
        }
        Ok(line)
    }
}

fn quote(value: &str) -> String {
    if value.contains(' ') {
        format!("\"{}\"", value.replace('"', "\\\""))
    } else {
        value
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('"', "\\\"")
    }
}

fn tokens(data: &str) -> Result<Vec<String>, DiscoveryError> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = data.chars();
    while let Some(character) = chars.next() {
        match character {
            '\\' => match chars.next() {
                Some('n') => current.push('\n'),
                Some('r') => current.push('\r'),
                Some('"') => current.push('"'),
                Some(other) => {
                    current.push('\\');
                    current.push(other);
                }
                None => current.push('\\'),
            },
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            other => current.push(other),
        }
    }
    if quoted {
        return Err(DiscoveryError::Malformed("unterminated quote".into()));
    }
    if !current.is_empty() {
        out.push(current);
    }
    Ok(out)
}

/// One listed game, as published by its host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobbyListing {
    pub id: String,
    pub locked: bool,
    pub hidden: bool,
    pub name: String,
    /// `w2_net::PROTOCOL_VERSION` of the hosting client.
    pub protocol: Option<u16>,
    /// Network gameplay rules version of the hosting client.
    pub rules: Option<u32>,
    pub players: Option<u8>,
    pub capacity: Option<u8>,
    /// The game asks joiners for a password (shown as "XXX"); the password
    /// itself is never listed.
    pub protected: bool,
    /// A room rather than a game.
    pub room: bool,
    /// The hosting player's name and how many members watch rather than
    /// play; hosts from before these were listed send neither.
    pub host: Option<String>,
    pub watchers: Option<u8>,
}

impl LobbyListing {
    fn from_line(line: &Line) -> Result<Self, DiscoveryError> {
        let id = line
            .params
            .first()
            .ok_or_else(|| DiscoveryError::Malformed("lobby without an id".into()))?
            .clone();
        let flags = &line.params[1..];
        Ok(Self {
            id,
            locked: flags.iter().any(|flag| flag == "locked"),
            hidden: flags.iter().any(|flag| flag == "hidden"),
            name: line.value("name").unwrap_or("Worms 2 game").to_owned(),
            protocol: line.value("protocol").and_then(|value| value.parse().ok()),
            rules: line.value("rules").and_then(|value| value.parse().ok()),
            players: line.value("players").and_then(|value| value.parse().ok()),
            capacity: line.value("capacity").and_then(|value| value.parse().ok()),
            protected: line.value("protected") == Some("1"),
            room: line.value("kind") == Some("room"),
            host: line.value("host").map(str::to_owned),
            watchers: line.value("watchers").and_then(|value| value.parse().ok()),
        })
    }

    /// Whether this client can join: same protocol and rules, and open.
    pub fn compatible(&self, protocol: u16, rules: u32) -> bool {
        !self.locked && self.protocol == Some(protocol) && self.rules == Some(rules)
    }
}

/// Public listing metadata a host advertises; no credentials or assets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobbyAdvert {
    pub name: String,
    pub protocol: u16,
    pub rules: u32,
    pub players: u8,
    pub capacity: u8,
    pub protected: bool,
    /// Lists a room rather than a game.
    pub room: bool,
    /// The hosting player's name.
    pub host: String,
    /// Members watching rather than playing (games only).
    pub watchers: Option<u8>,
}

/// Listed text: no control characters, at most [`MAX_LISTED_NAME`].
fn listed_text(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .take(MAX_LISTED_NAME)
        .collect()
}

impl LobbyAdvert {
    fn pairs(&self) -> Vec<(String, String)> {
        let name = listed_text(&self.name);
        let name = if name.trim().is_empty() {
            "Worms 2 game".to_owned()
        } else {
            name
        };
        let mut pairs = vec![
            ("name".into(), name),
            ("protocol".into(), self.protocol.to_string()),
            ("rules".into(), self.rules.to_string()),
            ("players".into(), self.players.to_string()),
            ("capacity".into(), self.capacity.to_string()),
            ("protected".into(), u8::from(self.protected).to_string()),
            (
                "kind".into(),
                if self.room { "room" } else { "game" }.to_owned(),
            ),
        ];
        // The service refuses empty values, so an unnamed host is left out.
        let host = listed_text(&self.host);
        if !host.trim().is_empty() {
            pairs.push(("host".into(), host));
        }
        if let Some(watchers) = self.watchers {
            pairs.push(("watchers".into(), watchers.to_string()));
        }
        pairs
    }
}

/// A connected nohub session.
pub struct NohubClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next_id: u64,
}

impl NohubClient {
    /// Connect within [`CONNECT_DEADLINE`] and select the Worms 2 game.
    pub fn connect(service: &str) -> Result<Self, DiscoveryError> {
        let addresses: Vec<SocketAddr> = service
            .to_socket_addrs()
            .map_err(|error| DiscoveryError::Unavailable(format!("{service}: {error}")))?
            .collect();
        let mut last = String::from("no address");
        for address in addresses {
            match TcpStream::connect_timeout(&address, CONNECT_DEADLINE) {
                Ok(stream) => return Self::from_stream(stream),
                Err(error) => last = format!("{address}: {error}"),
            }
        }
        Err(DiscoveryError::Unavailable(last))
    }

    fn from_stream(stream: TcpStream) -> Result<Self, DiscoveryError> {
        let unavailable = |error: std::io::Error| DiscoveryError::Unavailable(error.to_string());
        stream.set_nodelay(true).map_err(unavailable)?;
        stream
            .set_read_timeout(Some(REQUEST_DEADLINE))
            .map_err(unavailable)?;
        stream
            .set_write_timeout(Some(REQUEST_DEADLINE))
            .map_err(unavailable)?;
        let writer = stream.try_clone().map_err(unavailable)?;
        let mut client = Self {
            reader: BufReader::new(stream),
            writer,
            next_id: 0,
        };
        client.ok(Line::request("session/set-game", "").param(NOHUB_GAME))?;
        Ok(client)
    }

    fn id(&mut self) -> String {
        self.next_id += 1;
        format!("w2{:010}", self.next_id)
    }

    fn read_line(&mut self) -> Result<Line, DiscoveryError> {
        let mut text = String::new();
        let read = self
            .reader
            .by_ref()
            .take(MAX_LINE_BYTES as u64)
            .read_line(&mut text)
            .map_err(|error| DiscoveryError::Unavailable(error.to_string()))?;
        if read == 0 {
            return Err(DiscoveryError::Unavailable(
                "the service closed the connection".into(),
            ));
        }
        let Some(text) = text.strip_suffix('\n') else {
            return Err(DiscoveryError::Malformed("overlong reply".into()));
        };
        let line = Line::parse(text)?;
        if line.name == "error" && line.kind == Kind::Simple {
            return Err(refusal(&line));
        }
        Ok(line)
    }

    /// Send a request and read replies until its exchange produces one.
    fn exchange(&mut self, mut request: Line) -> Result<Line, DiscoveryError> {
        request.id = self.id();
        let mut text = request.encode()?;
        text.push('\n');
        self.writer
            .write_all(text.as_bytes())
            .map_err(|error| DiscoveryError::Unavailable(error.to_string()))?;
        loop {
            let line = self.read_line()?;
            if line.id == request.id {
                return match line.kind {
                    Kind::Error => Err(refusal(&line)),
                    _ => Ok(line),
                };
            }
        }
    }

    fn ok(&mut self, request: Line) -> Result<(), DiscoveryError> {
        let reply = self.exchange(request)?;
        if reply.kind == Kind::Success {
            Ok(())
        } else {
            Err(DiscoveryError::Malformed(format!("{:?} reply", reply.kind)))
        }
    }

    /// List the public Worms 2 lobbies, bounded to [`MAX_LISTED`].
    pub fn list(&mut self) -> Result<Vec<LobbyListing>, DiscoveryError> {
        let mut request = Line::request("lobby/list", "");
        request.id = self.id();
        let mut text = request.encode()?;
        text.push('\n');
        self.writer
            .write_all(text.as_bytes())
            .map_err(|error| DiscoveryError::Unavailable(error.to_string()))?;
        let mut lobbies = Vec::new();
        loop {
            let line = self.read_line()?;
            if line.id != request.id {
                continue;
            }
            match line.kind {
                Kind::Error => return Err(refusal(&line)),
                Kind::Stream if line.params.is_empty() && line.pairs.is_empty() => {
                    return Ok(lobbies);
                }
                Kind::Stream => {
                    if lobbies.len() < MAX_LISTED {
                        lobbies.push(LobbyListing::from_line(&line)?);
                    }
                }
                _ => return Err(DiscoveryError::Malformed("unexpected list reply".into())),
            }
        }
    }

    /// Advertise a hosted game at the transport's public join `address`.
    pub fn create(
        &mut self,
        address: &str,
        advert: &LobbyAdvert,
    ) -> Result<LobbyListing, DiscoveryError> {
        let mut request = Line::request("lobby/create", "").param(address);
        request.pairs = advert.pairs();
        let reply = self.exchange(request)?;
        LobbyListing::from_line(&reply)
    }

    /// Replace the advert of an owned lobby (e.g. player count).
    pub fn update(&mut self, lobby: &str, advert: &LobbyAdvert) -> Result<(), DiscoveryError> {
        let mut request = Line::request("lobby/set-data", "").param(lobby);
        request.pairs = advert.pairs();
        self.ok(request)
    }

    /// Resolve a listed lobby to its host's join address.
    pub fn join(&mut self, lobby: &str) -> Result<String, DiscoveryError> {
        let reply = self.exchange(Line::request("lobby/join", "").param(lobby))?;
        reply
            .params
            .first()
            .cloned()
            .ok_or_else(|| DiscoveryError::Malformed("join reply without an address".into()))
    }

    /// This client's address as the service sees it (its public IP).
    pub fn whereami(&mut self) -> Result<String, DiscoveryError> {
        let reply = self.exchange(Line::request("whereami", ""))?;
        reply
            .params
            .first()
            .cloned()
            .ok_or_else(|| DiscoveryError::Malformed("whereami reply without an address".into()))
    }

    pub fn lock(&mut self, lobby: &str, locked: bool) -> Result<(), DiscoveryError> {
        let name = if locked { "lobby/lock" } else { "lobby/unlock" };
        self.ok(Line::request(name, "").param(lobby))
    }

    /// Drop an owned lobby from listings; `join` still resolves it by id,
    /// which makes the id a private game's join code.
    pub fn hide(&mut self, lobby: &str) -> Result<(), DiscoveryError> {
        self.ok(Line::request("lobby/hide", "").param(lobby))
    }

    pub fn delete(&mut self, lobby: &str) -> Result<(), DiscoveryError> {
        self.ok(Line::request("lobby/delete", "").param(lobby))
    }
}

fn refusal(line: &Line) -> DiscoveryError {
    DiscoveryError::Refused {
        kind: line.params.first().cloned().unwrap_or_default(),
        message: line
            .params
            .get(1)
            .cloned()
            .unwrap_or_else(|| "request refused".into()),
    }
}

impl std::error::Error for DiscoveryError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_without_host_or_watchers_still_parse() {
        let old = Line::parse("lobby/list|w2 abc name=Game protocol=8 rules=1").unwrap();
        let listing = LobbyListing::from_line(&old).unwrap();
        assert_eq!((listing.host, listing.watchers), (None, None));
        let new = Line::parse("lobby/list|w2 abc name=Game host=\"Ann B\" watchers=2").unwrap();
        let listing = LobbyListing::from_line(&new).unwrap();
        assert_eq!(listing.host.as_deref(), Some("Ann B"));
        assert_eq!(listing.watchers, Some(2));
    }

    #[test]
    fn adverts_list_host_and_watchers_only_when_known() {
        let advert = LobbyAdvert {
            name: "Game".into(),
            protocol: 8,
            rules: 1,
            players: 3,
            capacity: 6,
            protected: false,
            room: false,
            host: "Ann".into(),
            watchers: Some(1),
        };
        let pairs = advert.pairs();
        assert!(pairs.contains(&("host".into(), "Ann".into())));
        assert!(pairs.contains(&("watchers".into(), "1".into())));
        let room = LobbyAdvert {
            host: " ".into(),
            watchers: None,
            room: true,
            ..advert
        };
        let pairs = room.pairs();
        assert!(
            !pairs
                .iter()
                .any(|(key, _)| key == "host" || key == "watchers")
        );
        // Every pair stays encodable: the service refuses empty values.
        let mut line = Line::request("lobby/create", "x").param("enet://1.2.3.4:5");
        line.pairs = pairs;
        assert!(line.encode().is_ok());
    }
}
