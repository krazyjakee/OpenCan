//! Lockstep pacing: joiner lead sizing and host slack reporting (#85).
use super::*;

/// A joiner starts with its frames this many ticks beyond one measured round
/// trip ahead of the first open tick, covering both ends' poll and step
/// cadence, until the host's pacing reports size its lead (#85).
const LEAD_MARGIN: u64 = 3;
/// The lead (ticks) while the transport has no round-trip estimate.
const UNKNOWN_RTT_LEAD: u64 = 8;
/// The fewest ticks a joiner's frames should reach the host ahead of the
/// tick it orders: one absorbs a step's jitter at either end.
const TARGET_SLACK: i8 = 1;

/// How far past the first open tick a joiner sends frames. Without a lead
/// every tick would wait a full round trip for the joiner's next frame, so
/// the match ran at a fraction of real time. The host paces the match; its
/// own frames need no lead. The lead is one measured round trip plus a
/// margin, offset by `adjust`, which the host's pacing reports move (see
/// [`paced`]): ENet's round trip includes each end's service interval, so a
/// fixed margin kept LAN frames ticks earlier than needed. `adjust` is kept
/// to what the lead can use: at least one tick, within the window.
pub(super) fn lead_ticks(
    rtt: Option<std::time::Duration>,
    adjust: &mut i64,
    input_delay: u8,
) -> u64 {
    let base = rtt
        .map_or(UNKNOWN_RTT_LEAD, |rtt| {
            let step = crate::fixed_step::STEP_INTERVAL.as_millis();
            u64::try_from(rtt.as_millis().div_ceil(step))
                .unwrap_or(u64::MAX)
                .saturating_add(LEAD_MARGIN)
        })
        .min(w2_net::FUTURE_TICKS) as i64;
    let most = (w2_net::FUTURE_TICKS - 1 - u64::from(input_delay)) as i64;
    *adjust = (*adjust).clamp(1 - base, most - base);
    (base + *adjust) as u64
}

/// A joiner's lead adjustment after the host's pacing report of `slack`:
/// it grows quickly when the host waited (two ticks) or had no slack (one),
/// and shrinks one tick per report, at most one per hash window, while its
/// frames arrive earlier than needed.
pub(super) fn paced(adjust: i64, slack: i8) -> i64 {
    let step = match slack {
        i8::MIN..=-1 => 2,
        0 => 1,
        TARGET_SLACK => 0,
        _ => -1,
    };
    let bound = w2_net::FUTURE_TICKS as i64;
    (adjust + step).clamp(-bound, bound)
}

/// Host: how early one joiner's frames reached it over the current hash
/// window (#85).
pub(super) struct Slack {
    pub(super) peer: PeerId,
    /// The fewest ticks its frames ran past a tick the host ordered.
    pub(super) least: u64,
    /// The host waited for its frames and has told it so.
    pub(super) waited: bool,
}

impl<T: SessionTransport> NetworkSessionDriver<T> {
    /// Host: it ended a step waiting for `peer`'s frame. The joiner hears
    /// at once, once per wait, so its lead grows within a round trip.
    pub(super) fn waited_for(&mut self, peer: PeerId) {
        self.stalls += 1;
        if self.stalled == Some(peer) {
            return;
        }
        self.stalled = Some(peer);
        match self.pacing.iter_mut().find(|slack| slack.peer == peer) {
            Some(slack) => slack.waited = true,
            None => self.pacing.push(Slack {
                peer,
                least: 0,
                waited: true,
            }),
        }
        self.pace(peer, -1);
    }

    /// Host, at each hash window: tell each joiner whose frames ran other
    /// than [`TARGET_SLACK`] ticks early at the least, unless it already
    /// heard that the host waited. A joiner on target hears nothing.
    pub(super) fn report_pace(&mut self) {
        for slack in std::mem::take(&mut self.pacing) {
            let least = i8::try_from(slack.least).unwrap_or(i8::MAX);
            if !slack.waited && least != TARGET_SLACK {
                self.pace(slack.peer, least);
            }
        }
    }

    fn pace(&mut self, peer: PeerId, slack: i8) {
        let Some(config) = &self.config else {
            return;
        };
        let message = Message::Pace {
            session: config.session,
            revision: config.revision,
            slack,
        };
        // Advice only: a joiner that just left simply misses it.
        if let Ok(bytes) = message.encode() {
            let _ = self.transport.send(Some(peer), Channel::Reliable, &bytes);
        }
    }
}
