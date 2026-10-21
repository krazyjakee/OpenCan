//! The deterministic in-memory test network.
use super::*;

fn check_size(bytes: &[u8]) -> Result<(), TransportError> {
    if bytes.len() > MAX_FRAME_BYTES {
        return Err(TransportError::MessageTooLarge { bytes: bytes.len() });
    }
    Ok(())
}

#[derive(Default)]
struct Endpoint {
    open: bool,
    token: u64,
    inbox: VecDeque<PeerEvent>,
}

#[derive(Default)]
struct Network {
    host_open: bool,
    host_inbox: VecDeque<PeerEvent>,
    /// Index `i` is joiner `PeerId(i + 2)`; identities are never reused.
    joiners: Vec<Endpoint>,
    next_token: u64,
    /// Remaining joins to refuse, for connection-failure tests.
    refuse: Option<String>,
}

impl Network {
    fn joiner(&mut self, peer: PeerId) -> Option<&mut Endpoint> {
        let index = usize::try_from(peer.0.checked_sub(2)?).ok()?;
        self.joiners.get_mut(index)
    }
}

/// A deterministic in-memory network for automated two-peer tests. Delivery is
/// immediate and ordered on both channels; nothing touches a socket or clock.
#[derive(Clone, Default)]
pub struct LoopbackNetwork(Rc<RefCell<Network>>);

impl LoopbackNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open the hosting endpoint. A network has at most one host.
    pub fn host(&self) -> Result<LoopbackTransport, TransportError> {
        let mut network = self.0.borrow_mut();
        if network.host_open {
            return Err(TransportError::Failed(
                "this loopback network already has a host".into(),
            ));
        }
        network.host_open = true;
        Ok(LoopbackTransport {
            network: self.clone(),
            peer: Some(HOST_PEER),
            token: 0,
        })
    }

    /// Connect a new joiner, which receives the next unused identity.
    pub fn join(&self) -> Result<LoopbackTransport, TransportError> {
        let mut network = self.0.borrow_mut();
        if let Some(reason) = network.refuse.take() {
            return Err(TransportError::Failed(format!(
                "the connection was refused: {reason}"
            )));
        }
        if !network.host_open {
            return Err(TransportError::NotConnected);
        }
        network.next_token += 1;
        let token = network.next_token;
        let peer = PeerId(u32::try_from(network.joiners.len() + 2).unwrap_or(u32::MAX));
        let mut joiner = Endpoint {
            open: true,
            token,
            inbox: VecDeque::new(),
        };
        joiner.inbox.push_back(PeerEvent::Connected {
            peer: HOST_PEER,
            reconnect: false,
        });
        network.joiners.push(joiner);
        network.host_inbox.push_back(PeerEvent::Connected {
            peer,
            reconnect: false,
        });
        Ok(LoopbackTransport {
            network: self.clone(),
            peer: Some(peer),
            token,
        })
    }

    /// Rebind a disconnected joiner's identity, as its private token allows.
    pub fn reconnect(
        &self,
        previous: &LoopbackTransport,
    ) -> Result<LoopbackTransport, TransportError> {
        let peer = previous.peer.ok_or(TransportError::NotConnected)?;
        let mut network = self.0.borrow_mut();
        if !network.host_open {
            return Err(TransportError::NotConnected);
        }
        let joiner = network
            .joiner(peer)
            .ok_or(TransportError::UnknownPeer(peer))?;
        if joiner.open || joiner.token != previous.token {
            return Err(TransportError::Failed(
                "the reconnection token does not match an interrupted connection".into(),
            ));
        }
        joiner.open = true;
        joiner.inbox.clear();
        joiner.inbox.push_back(PeerEvent::Connected {
            peer: HOST_PEER,
            reconnect: true,
        });
        network.host_inbox.push_back(PeerEvent::Connected {
            peer,
            reconnect: true,
        });
        Ok(LoopbackTransport {
            network: self.clone(),
            peer: Some(peer),
            token: previous.token,
        })
    }

    /// Simulate a lost connection: both sides observe a timeout.
    pub fn sever(&self, peer: PeerId) {
        let mut network = self.0.borrow_mut();
        if peer == HOST_PEER {
            network.host_open = false;
            for joiner in network.joiners.iter_mut().filter(|joiner| joiner.open) {
                joiner.open = false;
                joiner.inbox.push_back(PeerEvent::Disconnected {
                    peer: HOST_PEER,
                    reason: DisconnectReason::TimedOut,
                });
            }
            return;
        }
        let Some(joiner) = network.joiner(peer).filter(|joiner| joiner.open) else {
            return;
        };
        joiner.open = false;
        joiner.inbox.push_back(PeerEvent::Disconnected {
            peer: HOST_PEER,
            reason: DisconnectReason::TimedOut,
        });
        network.host_inbox.push_back(PeerEvent::Disconnected {
            peer,
            reason: DisconnectReason::TimedOut,
        });
    }

    /// Refuse the next join with a readable reason.
    pub fn refuse_next_join(&self, reason: impl Into<String>) {
        self.0.borrow_mut().refuse = Some(reason.into());
    }
}

pub struct LoopbackTransport {
    network: LoopbackNetwork,
    peer: Option<PeerId>,
    token: u64,
}

impl fmt::Debug for LoopbackTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The reconnect token is private to the transport, even in diagnostics.
        f.debug_struct("LoopbackTransport")
            .field("peer", &self.peer)
            .finish_non_exhaustive()
    }
}

impl LoopbackTransport {
    fn is_host(&self) -> bool {
        self.peer == Some(HOST_PEER)
    }
}

impl SessionTransport for LoopbackTransport {
    fn round_trip_time(&self, peer: PeerId) -> Option<std::time::Duration> {
        let network = self.network.0.borrow();
        let joiner_open = |peer: PeerId| {
            peer.0
                .checked_sub(2)
                .and_then(|index| network.joiners.get(index as usize))
                .is_some_and(|joiner| joiner.open)
        };
        let connected = network.host_open
            && if self.is_host() {
                joiner_open(peer)
            } else {
                peer == HOST_PEER && self.peer.is_some_and(joiner_open)
            };
        connected.then_some(std::time::Duration::ZERO)
    }
    fn local_peer(&self) -> Option<PeerId> {
        self.peer
    }

    fn send(
        &mut self,
        to: Option<PeerId>,
        channel: Channel,
        bytes: &[u8],
    ) -> Result<(), TransportError> {
        check_size(bytes)?;
        let local = self.peer.ok_or(TransportError::NotConnected)?;
        let mut network = self.network.0.borrow_mut();
        if self.is_host() {
            if !network.host_open {
                return Err(TransportError::Closed);
            }
            let message = || PeerEvent::Message {
                peer: HOST_PEER,
                channel,
                bytes: bytes.to_vec(),
            };
            match to {
                None => {
                    for joiner in network.joiners.iter_mut().filter(|joiner| joiner.open) {
                        joiner.inbox.push_back(message());
                    }
                }
                Some(peer) => network
                    .joiner(peer)
                    .filter(|joiner| joiner.open)
                    .ok_or(TransportError::UnknownPeer(peer))?
                    .inbox
                    .push_back(message()),
            }
            return Ok(());
        }
        if to.is_some_and(|peer| peer != HOST_PEER) {
            return Err(TransportError::UnknownPeer(to.unwrap_or(HOST_PEER)));
        }
        let open = network.joiner(local).is_some_and(|joiner| joiner.open);
        if !open || !network.host_open {
            return Err(TransportError::NotConnected);
        }
        network.host_inbox.push_back(PeerEvent::Message {
            peer: local,
            channel,
            bytes: bytes.to_vec(),
        });
        Ok(())
    }

    fn poll(&mut self, out: &mut Vec<PeerEvent>) -> Result<(), TransportError> {
        let local = self.peer.ok_or(TransportError::NotConnected)?;
        let mut network = self.network.0.borrow_mut();
        if self.is_host() {
            out.extend(network.host_inbox.drain(..));
        } else if let Some(joiner) = network.joiner(local)
            && joiner.token == self.token
        {
            out.extend(joiner.inbox.drain(..));
        }
        Ok(())
    }

    fn disconnect(&mut self, peer: Option<PeerId>) {
        let Some(local) = self.peer else {
            return;
        };
        let mut network = self.network.0.borrow_mut();
        if self.is_host() {
            let all = peer.is_none();
            if all {
                network.host_open = false;
            }
            let mut departed = Vec::new();
            for (index, joiner) in network.joiners.iter_mut().enumerate() {
                let id = PeerId(u32::try_from(index + 2).unwrap_or(u32::MAX));
                if joiner.open && (all || peer == Some(id)) {
                    joiner.open = false;
                    joiner.inbox.push_back(PeerEvent::Disconnected {
                        peer: HOST_PEER,
                        reason: DisconnectReason::Closed,
                    });
                    departed.push(id);
                }
            }
            if !all {
                for id in departed {
                    network.host_inbox.push_back(PeerEvent::Disconnected {
                        peer: id,
                        reason: DisconnectReason::Local,
                    });
                }
            }
            return;
        }
        let Some(joiner) = network.joiner(local).filter(|joiner| joiner.open) else {
            return;
        };
        joiner.open = false;
        // Deliberate leave: the token is retired, so no rebind is possible.
        joiner.token = 0;
        network.host_inbox.push_back(PeerEvent::Disconnected {
            peer: local,
            reason: DisconnectReason::Closed,
        });
    }
}
