//! Noray connectivity: registration, UDP NAT punch-through and relay.
//!
//! Noray (github.com/foxssake/noray) speaks newline-terminated `command data`
//! lines over TCP. A participant sends `register-host` and receives `set-oid`
//! (public id, shared through the lobby) and `set-pid` (private id). It then
//! sends the pid from the exact UDP socket ENet will use, so Noray learns that
//! socket's external address; the registrar answers `OK`. `connect <oid>`
//! makes Noray send `connect <address:port>` to both sides for punch-through;
//! `connect-relay <oid>` makes it answer `connect-relay <port>` on the Noray
//! server instead. The private id never leaves this module.
use super::enet::{EnetTransport, Limits, ReconnectTicket};
use super::{Channel, PeerEvent, SessionTransport, TransportError};
use std::{
    io::{ErrorKind, Read, Write},
    net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket},
    time::{Duration, Instant},
};
use w2_net::PeerId;

pub const DEFAULT_TCP_PORT: u16 = 8890;
pub const DEFAULT_REGISTRAR_PORT: u16 = 8809;
const MAX_LINE: usize = 512;
/// Noray issues 21-character public and 128-character private ids by default.
const MAX_ID: usize = 256;
const SERVICE: &str = "Noray";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NorayConfig {
    /// Host name or address of a public or self-hosted Noray server.
    pub server: String,
    pub tcp_port: u16,
    pub registrar_port: u16,
    /// Bound on every connection, registration and introduction wait.
    pub timeout: Duration,
}
impl NorayConfig {
    pub fn new(server: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            tcp_port: DEFAULT_TCP_PORT,
            registrar_port: DEFAULT_REGISTRAR_PORT,
            timeout: Duration::from_secs(8),
        }
    }
}

fn unavailable(detail: impl Into<String>) -> TransportError {
    TransportError::ServiceUnavailable {
        service: SERVICE,
        detail: detail.into(),
    }
}
/// Noray reports a failed command with that command's name and one quoted
/// parameter, for example `connect "Error: Unknown host oid: …"`.
fn quoted_error(data: &str) -> Option<&str> {
    data.strip_prefix('"')?.strip_suffix('"')
}
fn valid_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A peer address Noray introduced: direct (punch-through) or its relay port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Introduction {
    Direct(SocketAddr),
    Relay(SocketAddr),
}
impl Introduction {
    pub fn address(self) -> SocketAddr {
        match self {
            Self::Direct(a) | Self::Relay(a) => a,
        }
    }
}

pub struct NorayClient {
    stream: TcpStream,
    server: IpAddr,
    config: NorayConfig,
    buffer: Vec<u8>,
    oid: Option<String>,
    pid: Option<String>,
}
impl std::fmt::Debug for NorayClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The private id is a credential for this registration.
        f.debug_struct("NorayClient")
            .field("server", &self.server)
            .field("oid", &self.oid)
            .finish_non_exhaustive()
    }
}
impl NorayClient {
    pub fn connect(config: NorayConfig) -> Result<Self, TransportError> {
        let addresses: Vec<SocketAddr> = (config.server.as_str(), config.tcp_port)
            .to_socket_addrs()
            .map_err(|e| unavailable(format!("cannot resolve {}: {e}", config.server)))?
            .collect();
        let mut last = None;
        for address in addresses {
            match TcpStream::connect_timeout(&address, config.timeout) {
                Ok(stream) => {
                    stream
                        .set_nodelay(true)
                        .and_then(|()| stream.set_nonblocking(true))
                        .map_err(|e| unavailable(e.to_string()))?;
                    return Ok(Self {
                        stream,
                        server: address.ip(),
                        config,
                        buffer: Vec::new(),
                        oid: None,
                        pid: None,
                    });
                }
                Err(error) => last = Some(error),
            }
        }
        Err(unavailable(format!(
            "cannot reach {}:{}{}",
            config.server,
            config.tcp_port,
            last.map_or(String::new(), |e| format!(" ({e})"))
        )))
    }
    pub fn server(&self) -> IpAddr {
        self.server
    }
    fn command(&mut self, command: &str, data: Option<&str>) -> Result<(), TransportError> {
        let line = match data {
            Some(data) => format!("{command} {data}\n"),
            None => format!("{command}\n"),
        };
        let deadline = Instant::now() + self.config.timeout;
        let mut written = 0;
        while written < line.len() {
            match self.stream.write(&line.as_bytes()[written..]) {
                Ok(0) => return Err(unavailable("the server closed the connection")),
                Ok(n) => written += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(unavailable(format!("cannot send to the server: {e}"))),
            }
        }
        Ok(())
    }
    /// Read one complete line if available. Never blocks.
    fn line(&mut self) -> Result<Option<(String, String)>, TransportError> {
        loop {
            if let Some(end) = self.buffer.iter().position(|b| *b == b'\n') {
                let raw: Vec<u8> = self.buffer.drain(..=end).collect();
                let text = std::str::from_utf8(&raw[..end])
                    .map_err(|_| unavailable("the server sent invalid text"))?
                    .trim_end_matches('\r');
                let (command, data) = text.split_once(' ').unwrap_or((text, ""));
                return Ok(Some((command.to_owned(), data.to_owned())));
            }
            if self.buffer.len() > MAX_LINE {
                return Err(unavailable("the server sent an overlong line"));
            }
            let mut chunk = [0; MAX_LINE];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(unavailable("the server closed the connection")),
                Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(unavailable(format!("connection to the server failed: {e}"))),
            }
        }
    }
    fn wait<T>(
        &mut self,
        mut accept: impl FnMut(&mut Self, &str, &str) -> Result<Option<T>, TransportError>,
    ) -> Result<T, TransportError> {
        let deadline = Instant::now() + self.config.timeout;
        loop {
            while let Some((command, data)) = self.line()? {
                if let Some(value) = accept(self, &command, &data)? {
                    return Ok(value);
                }
            }
            if Instant::now() >= deadline {
                return Err(unavailable(format!(
                    "no answer within {} seconds",
                    self.config.timeout.as_secs()
                )));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    /// Obtain this participant's public and private ids.
    pub fn register(&mut self) -> Result<String, TransportError> {
        self.command("register-host", None)?;
        let (oid, _) = self.wait(|client, command, data| {
            if matches!(command, "set-oid" | "set-pid")
                && let Some(error) = quoted_error(data)
            {
                return Err(unavailable(format!("registration refused: {error}")));
            }
            match command {
                "set-oid" if valid_id(data) => client.oid = Some(data.to_owned()),
                "set-pid" if valid_id(data) => client.pid = Some(data.to_owned()),
                "set-oid" | "set-pid" => return Err(unavailable("the server sent an invalid id")),
                "error" => return Err(unavailable(format!("registration refused: {data}"))),
                _ => {}
            }
            Ok(client.oid.clone().zip(client.pid.clone()))
        })?;
        Ok(oid)
    }
    /// Teach Noray the external address of `socket`, the socket ENet will use.
    pub fn register_remote(&self, socket: &UdpSocket) -> Result<(), TransportError> {
        let pid = self
            .pid
            .as_deref()
            .ok_or_else(|| unavailable("not registered"))?;
        let registrar = SocketAddr::new(self.server, self.config.registrar_port);
        socket
            .set_read_timeout(Some(Duration::from_millis(100)))
            .map_err(|e| unavailable(e.to_string()))?;
        let deadline = Instant::now() + self.config.timeout;
        let mut reply = [0; 64];
        let result = loop {
            if Instant::now() >= deadline {
                break Err(unavailable("the address registrar did not answer"));
            }
            if let Err(e) = socket.send_to(pid.as_bytes(), registrar) {
                break Err(unavailable(format!(
                    "cannot reach the address registrar: {e}"
                )));
            }
            match socket.recv_from(&mut reply) {
                Ok((n, from)) if from.ip() == self.server => {
                    break if &reply[..n] == b"OK" {
                        Ok(())
                    } else {
                        Err(unavailable(format!(
                            "address registration refused: {}",
                            String::from_utf8_lossy(&reply[..n])
                        )))
                    };
                }
                Ok(_) => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
                Err(e) => break Err(unavailable(format!("address registration failed: {e}"))),
            }
        };
        socket
            .set_read_timeout(None)
            .map_err(|e| unavailable(e.to_string()))?;
        result
    }
    /// Ask Noray to introduce this participant to the host with public `oid`.
    pub fn request(&mut self, oid: &str, relay: bool) -> Result<(), TransportError> {
        if !valid_id(oid) {
            return Err(unavailable("the lobby supplied an invalid host id"));
        }
        self.command(if relay { "connect-relay" } else { "connect" }, Some(oid))
    }
    /// Next introduction, if one has arrived. Never blocks.
    pub fn poll(&mut self) -> Result<Option<Introduction>, TransportError> {
        while let Some((command, data)) = self.line()? {
            if let Some(introduction) = self.introduction(&command, &data)? {
                return Ok(Some(introduction));
            }
        }
        Ok(None)
    }
    fn introduction(
        &self,
        command: &str,
        data: &str,
    ) -> Result<Option<Introduction>, TransportError> {
        if matches!(command, "connect" | "connect-relay")
            && let Some(error) = quoted_error(data)
        {
            return Err(unavailable(format!("connection refused: {error}")));
        }
        match command {
            "connect" => data
                .parse::<SocketAddr>()
                .map(|a| Some(Introduction::Direct(a)))
                .map_err(|_| unavailable("the server sent an invalid peer address")),
            "connect-relay" => data
                .parse::<u16>()
                .ok()
                .filter(|port| *port != 0)
                .map(|port| Some(Introduction::Relay(SocketAddr::new(self.server, port))))
                .ok_or_else(|| unavailable("the server sent an invalid relay port")),
            "error" => Err(unavailable(format!("connection refused: {data}"))),
            _ => Ok(None),
        }
    }
    /// Wait (bounded) for the introduction answering `request`.
    pub fn wait_introduction(&mut self) -> Result<Introduction, TransportError> {
        self.wait(|client, command, data| client.introduction(command, data))
    }
}

/// A host's finished Noray registration and the UDP socket Noray knows,
/// before ENet opens on it. Registering waits on the network (up to the
/// config's timeout per step), so it can run on a worker thread.
#[derive(Debug)]
pub struct NorayRegistration {
    client: NorayClient,
    oid: String,
    socket: UdpSocket,
}
impl NorayRegistration {
    pub fn register(config: NorayConfig) -> Result<Self, TransportError> {
        let mut client = NorayClient::connect(config)?;
        let oid = client.register()?;
        let socket = UdpSocket::bind(unspecified_for(client.server()))
            .map_err(|e| TransportError::Failed(format!("cannot open a UDP socket: {e}")))?;
        client.register_remote(&socket)?;
        Ok(Self {
            client,
            oid,
            socket,
        })
    }
    /// Open the ENet host on the registered socket.
    pub fn host(self, limits: Limits) -> Result<NorayHost, TransportError> {
        let transport = EnetTransport::host_on(self.socket, limits)?;
        Ok(NorayHost {
            transport,
            client: self.client,
            oid: self.oid,
        })
    }
}

/// A host registered with Noray. Its public id goes into the lobby listing;
/// each introduction opens the host socket's NAT mapping toward that joiner.
#[derive(Debug)]
pub struct NorayHost {
    pub transport: EnetTransport,
    client: NorayClient,
    oid: String,
}
impl NorayHost {
    pub fn start(config: NorayConfig, limits: Limits) -> Result<Self, TransportError> {
        NorayRegistration::register(config)?.host(limits)
    }
    #[cfg(test)]
    pub fn oid(&self) -> &str {
        &self.oid
    }
    /// The address to advertise in a lobby listing.
    pub fn join_address(&self) -> String {
        let server = match self.client.config.server.contains(':') {
            true => format!("[{}]", self.client.config.server),
            false => self.client.config.server.clone(),
        };
        format!(
            "noray://{server}:{}/{}",
            self.client.config.tcp_port, self.oid
        )
    }
    /// Service Noray introductions; `poll` also does this.
    pub fn poll_service(&mut self) -> Result<(), TransportError> {
        while let Some(introduction) = self.client.poll()? {
            self.transport.punch(introduction.address())?;
        }
        Ok(())
    }
}

impl SessionTransport for NorayHost {
    fn round_trip_time(&self, peer: PeerId) -> Option<Duration> {
        self.transport.round_trip_time(peer)
    }
    fn local_peer(&self) -> Option<PeerId> {
        self.transport.local_peer()
    }
    fn send(
        &mut self,
        to: Option<PeerId>,
        channel: Channel,
        bytes: &[u8],
    ) -> Result<(), TransportError> {
        self.transport.send(to, channel, bytes)
    }
    fn poll(&mut self, out: &mut Vec<PeerEvent>) -> Result<(), TransportError> {
        // A lost Noray connection only stops new introductions; admitted
        // players keep their direct or relayed ENet connection.
        let service = self.poll_service();
        self.transport.poll(out)?;
        service
    }
    fn disconnect(&mut self, peer: Option<PeerId>) {
        self.transport.disconnect(peer);
    }
}
/// Register a host with `server` (`name` or `name:port`); this waits on the
/// network, so callers with a UI run it on a worker thread.
pub fn register_host(server: &str) -> Result<NorayRegistration, TransportError> {
    let mut config = NorayConfig::new(server);
    if let Some((name, port)) = server.rsplit_once(':')
        && !name.contains(':')
        && let Ok(port) = port.parse()
    {
        config.server = name.to_owned();
        config.tcp_port = port;
    }
    NorayRegistration::register(config)
}
/// Host through `server` (`name` or `name:port`) for up to `max_peers` players.
pub fn host(server: &str, max_peers: usize) -> Result<NorayHost, TransportError> {
    register_host(server)?.host(host_limits(max_peers))
}
/// Open a registered host for up to `max_peers` players.
pub fn host_registered(
    registration: NorayRegistration,
    max_peers: usize,
) -> Result<NorayHost, TransportError> {
    registration.host(host_limits(max_peers))
}
fn host_limits(max_peers: usize) -> Limits {
    Limits {
        max_joiners: max_peers.saturating_sub(1),
        ..Limits::default()
    }
}
/// Join by public id: punch-through first, then the relay, within `deadline`.
pub fn connect(
    config: NorayConfig,
    host_oid: &str,
    relay: bool,
    ticket: Option<ReconnectTicket>,
    deadline: Duration,
) -> Result<EnetTransport, TransportError> {
    let started = Instant::now();
    let limits = Limits {
        connect: deadline,
        ..Limits::default()
    };
    if !relay {
        let mut config = config.clone();
        config.timeout = config.timeout.min(deadline / 2);
        if let Ok(mut transport) = join(config, host_oid, false, ticket.clone(), limits) {
            let punch_until = started + deadline / 2;
            let mut seen = Vec::new();
            while Instant::now() < punch_until {
                transport.poll(&mut seen)?;
                if transport.local_peer().is_some() {
                    transport.requeue(seen);
                    return Ok(transport);
                }
                if seen
                    .iter()
                    .any(|e| matches!(e, PeerEvent::Disconnected { .. }))
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
    let remaining = deadline.saturating_sub(started.elapsed());
    if remaining.is_zero() {
        return Err(unavailable("no connection within the time limit"));
    }
    let mut config = config;
    config.timeout = config.timeout.min(remaining);
    join(
        config,
        host_oid,
        true,
        ticket,
        Limits {
            connect: remaining,
            ..limits
        },
    )
}
/// Join a Noray-registered host by its public id, punching through NAT or,
/// with `relay`, connecting through the Noray relay.
pub fn join(
    config: NorayConfig,
    host_oid: &str,
    relay: bool,
    ticket: Option<ReconnectTicket>,
    limits: Limits,
) -> Result<EnetTransport, TransportError> {
    let mut client = NorayClient::connect(config)?;
    client.register()?;
    let socket = UdpSocket::bind(unspecified_for(client.server()))
        .map_err(|e| TransportError::Failed(format!("cannot open a UDP socket: {e}")))?;
    client.register_remote(&socket)?;
    client.request(host_oid, relay)?;
    let introduction = client.wait_introduction()?;
    let mut transport = EnetTransport::connect_on(socket, introduction.address(), ticket, limits)?;
    transport.punch(introduction.address())?;
    Ok(transport)
}
fn unspecified_for(server: IpAddr) -> SocketAddr {
    match server {
        IpAddr::V4(_) => SocketAddr::from(([0, 0, 0, 0], 0)),
        IpAddr::V6(_) => SocketAddr::from(([0u16; 8], 0)),
    }
}
