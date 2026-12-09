//! Connection latency formatting and quality bands for lobby and match UI.

use std::time::Duration;

/// Coarse latency quality band shown beside round-trip measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum PingQuality {
    Good,
    Fair,
    Poor,
}

/// Classify a peer round-trip time into a player-facing quality band.
pub(in crate::desktop) fn ping_quality(rtt: Duration) -> PingQuality {
    let ms = rtt.as_millis();
    if ms < 60 {
        PingQuality::Good
    } else if ms <= 140 {
        PingQuality::Fair
    } else {
        PingQuality::Poor
    }
}

/// Compact round-trip display text for lobby headers, member rows and overlays.
pub(in crate::desktop) fn format_ping(rtt: Duration) -> String {
    let ms = rtt.as_millis();
    if ms == 0 {
        "<1 ms".to_owned()
    } else {
        format!("{ms} ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_quality_bands_and_formatting_cover_boundaries() {
        assert_eq!(ping_quality(Duration::from_millis(0)), PingQuality::Good);
        assert_eq!(ping_quality(Duration::from_millis(59)), PingQuality::Good);
        assert_eq!(ping_quality(Duration::from_millis(60)), PingQuality::Fair);
        assert_eq!(ping_quality(Duration::from_millis(140)), PingQuality::Fair);
        assert_eq!(ping_quality(Duration::from_millis(141)), PingQuality::Poor);
        assert_eq!(format_ping(Duration::from_micros(400)), "<1 ms");
        assert_eq!(format_ping(Duration::from_millis(42)), "42 ms");
    }
}
