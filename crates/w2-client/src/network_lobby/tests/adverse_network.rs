//! Whole lobby-to-Results journeys through the seeded in-process fault
//! layer (latency, jitter and retransmission on the reliable channel). Both
//! peers must reach the same Results, canonical digest and accepted commands,
//! and no integrity report may diverge.

thread_local! {
    /// The first transport sends and arrivals of a traced journey.
    static TRACE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
