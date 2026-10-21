//! User-created rooms.
//!
//! The manual's Internet lobby (printed p.34) has rooms: groups of players
//! who chat and create games together, some password protected. Here a room
//! is a lobby with no Setup, hosted by its creator's own client like a game.
//! It has members, chat (with its private lines), a password,
//! capacity and dismissal, all from the ordinary lobby. Members announce the
//! games they host to the room, and the room host relays the list.
//!
//! A room is a separate connection from any game. Membership grants no
//! authority over a game's teams, spectators or host, and a room closing
//! (its creator leaving or disappearing) never touches a running match.
use super::*;
use w2_net::lobby::{MAX_ADDRESS_BYTES, RoomGame};

fn checked(game: RoomGame) -> Option<RoomGame> {
    let valid = !game.name.trim().is_empty()
        && game.address.len() <= MAX_ADDRESS_BYTES
        && (game.address.starts_with("enet://") || game.address.starts_with("noray://"))
        && game.players <= game.capacity
        && usize::from(game.capacity) <= MAX_PEERS;
    valid.then_some(game)
}

impl<T: SessionTransport> LobbyHost<T> {
    /// The games hosted in this room, the room host's own first.
    pub fn room_games(&self) -> &[RoomGame] {
        &self.room_games
    }

    /// Announce (or withdraw, with `None`) the room host's own game.
    pub fn announce(&mut self, game: Option<RoomGame>) -> Result<(), LobbyError> {
        let game = game.map(|game| RoomGame {
            host: HOST_PEER,
            ..game
        });
        self.set_room_game(HOST_PEER, game)
    }

    /// A member's announcement; malformed games are ignored.
    pub(super) fn accept_announcement(
        &mut self,
        peer: PeerId,
        game: Option<RoomGame>,
    ) -> Result<(), LobbyError> {
        let game = match game {
            Some(game) => match checked(RoomGame { host: peer, ..game }) {
                Some(game) => Some(game),
                None => return Ok(()),
            },
            None => None,
        };
        self.set_room_game(peer, game)
    }

    pub(super) fn forget_room_game(&mut self, peer: PeerId) -> Result<(), LobbyError> {
        if self.room_games.iter().any(|game| game.host == peer) {
            self.set_room_game(peer, None)?;
        }
        Ok(())
    }

    fn set_room_game(&mut self, peer: PeerId, game: Option<RoomGame>) -> Result<(), LobbyError> {
        let before = self.room_games.clone();
        self.room_games.retain(|existing| existing.host != peer);
        if let Some(game) = game {
            self.room_games.push(game);
            // Member order: the room host's own game first.
            let order: Vec<PeerId> = self.members.iter().map(|member| member.peer).collect();
            self.room_games.sort_by_key(|game| {
                order
                    .iter()
                    .position(|peer| *peer == game.host)
                    .unwrap_or(usize::MAX)
            });
        }
        if self.room_games == before {
            return Ok(());
        }
        self.events.push(LobbyEvent::RoomGamesChanged);
        send(
            &mut self.transport,
            None,
            &LobbyMessage::RoomGames(self.room_games.clone()),
        )
    }

    /// Send the current list to one member (on joining).
    pub(super) fn send_room_games(&mut self, peer: PeerId) -> Result<(), LobbyError> {
        if self.room_games.is_empty() {
            return Ok(());
        }
        send(
            &mut self.transport,
            Some(peer),
            &LobbyMessage::RoomGames(self.room_games.clone()),
        )
    }
}

impl<T: SessionTransport> LobbyGuest<T> {
    pub fn room_games(&self) -> &[RoomGame] {
        &self.room_games
    }

    /// Announce (or withdraw) the game this member hosts in the room.
    pub fn announce(&mut self, game: Option<RoomGame>) -> Result<(), LobbyError> {
        // The room host names the announcer from its connection.
        let host = self.local_peer().unwrap_or(HOST_PEER);
        self.request(LobbyMessage::AnnounceGame(
            game.map(|game| RoomGame { host, ..game }),
        ))
    }
}
