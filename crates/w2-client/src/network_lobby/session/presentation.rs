//! Terminal match-end presentation phasing (original 448170/4481e0/442ef0).
use super::*;

/// Original 448170/4481e0/442ef0 presentation phases. No canonical tick,
/// command, RNG, wall clock or transport handle belongs to this projection.
#[derive(Default)]
pub(super) struct FinishPresentation {
    pub(super) phase: u8,
    pub(super) finished: Vec<PeerId>,
    pub(super) departed: Vec<PeerId>,
    waiting: Vec<(PeerId, u16)>,
    hold: u16,
    pub(super) fade: u32,
}

impl FinishPresentation {
    pub(super) fn finished(&mut self, peer: PeerId) -> bool {
        if self.finished.contains(&peer) {
            return false;
        }
        self.finished.push(peer);
        true
    }

    pub(super) fn departed(&mut self, peer: PeerId) {
        if !self.departed.contains(&peer) {
            self.departed.push(peer);
        }
    }

    pub(super) fn begin(&mut self, players: impl Iterator<Item = PeerId>, local: PeerId) {
        self.finished(local);
        self.waiting = players
            .filter(|peer| *peer != local)
            .map(|peer| (peer, 1000))
            .collect();
        self.phase = 2;
        self.hold = 250;
        self.fade = 0;
    }

    pub(super) fn visit(&mut self) -> Vec<PeerId> {
        let mut expired = Vec::new();
        match self.phase {
            2 => {
                for (peer, remaining) in &mut self.waiting {
                    if self.finished.contains(peer) || self.departed.contains(peer) {
                        continue;
                    }
                    *remaining = remaining.saturating_sub(1);
                    if *remaining == 0 {
                        expired.push(*peer);
                    }
                }
                for peer in &expired {
                    self.departed(*peer);
                }
                if self
                    .waiting
                    .iter()
                    .all(|(peer, _)| self.finished.contains(peer) || self.departed.contains(peer))
                {
                    self.phase = 4;
                }
            }
            4 if self.hold > 0 => self.hold -= 1,
            4 if self.fade < 65536 => self.fade += 0x51e,
            4 => self.phase = 5,
            _ => {}
        }
        expired
    }
}

impl<T: SessionTransport> NetworkSessionDriver<T> {
    /// Normal terminal presentation advances at the existing 50Hz view visits,
    /// after authority froze. Each peer may wait at most 1000 visits for another.
    pub fn presentation_visit(&mut self) {
        for peer in self.finish.visit() {
            if self.is_host() {
                self.transport.disconnect(Some(peer));
            }
        }
    }

    pub fn terminal_ready(&self) -> bool {
        self.finish.phase == 5
    }

    pub fn terminal_fade(&self) -> u32 {
        self.finish.fade.min(65536)
    }
}
