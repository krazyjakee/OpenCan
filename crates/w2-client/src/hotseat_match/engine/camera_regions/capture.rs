//! Bounded, thread-local record of actual normal producer visits.
//! Test-only observation; no DTO is supplied to the gameplay camera by tests.
use super::actor::ActorCameraInput;
use std::cell::RefCell;

type Records = Vec<(Vec<i64>, Vec<u32>)>;
thread_local! {
    static RECORDS: RefCell<Option<Records>> = const { RefCell::new(None) };
}

pub(in crate::hotseat_match::engine) fn record(
    input: ActorCameraInput,
    group: usize,
    before: [u32; 5],
    after: [u32; 5],
) {
    RECORDS.with(|records| {
        let mut records = records.borrow_mut();
        let Some(records) = records.as_mut() else {
            return;
        };
        assert!(
            records.len() < 256,
            "one selected camera visit exceeded the evidence bound"
        );
        let mut row = vec![
            i64::from(input.controlled_13c),
            i64::from(input.team_kind),
            i64::from(input.local_kind_9d44),
            i64::from(input.replay_a788),
            i64::from(input.mode),
            i64::from(input.active_f0),
            i64::from(input.position.x),
            i64::from(input.position.y),
            i64::from(input.bounds[0]),
            i64::from(input.bounds[1]),
            i64::from(input.bounds[2]),
        ];
        row.extend(before.map(i64::from));
        let mut output = vec![group as u32];
        output.extend(after);
        records.push((row, output));
    });
}
