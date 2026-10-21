//! Successful actual suffix observation, without a second actor control pass.
use super::*;

#[test]
fn finish_observer_sees_reconciled_walk_and_action_poses_with_the_same_complete_owner() {
    let rows = floor_rows();
    let terrain = floor(&rows);
    for action_pose in [false, true] {
        let mut prefixed = actor(4 * ONE, 7);
        if action_pose {
            prefixed
                .enter_match_pose(
                    0x67,
                    true,
                    &[ProviderPhaseEntry {
                        resource_8: 0x18,
                        phase_c: 0x1234,
                        rate_10: ONE,
                        loop_14: 1,
                        divisor_18: 1,
                    }],
                )
                .unwrap();
        } else {
            prefixed.apply_input(terrain, 0x400).unwrap();
        }
        // The real reconciliation, not the prefix or principal entry, clears
        // this negative slope latch at a zero signed product.
        prefixed.reconcile.word_1a4 = -1;
        prefixed.advance_match_prefix(terrain).unwrap();
        assert_eq!(prefixed.reconcile().word_1a4, -1);
        let phase_after_prefix = prefixed.words().provider.current.phase_c;
        let mut reference = prefixed;
        let mut observed = prefixed;
        let mut reference_random = GameRandomStreams::from_states(RNG);
        let mut observed_random = reference_random;
        reference
            .finish_match_control_observed(terrain, &mut reference_random, |_| {})
            .unwrap();
        let mut suffix_snapshot = None;
        observed
            .finish_match_control_observed(terrain, &mut observed_random, |current| {
                assert_eq!(current.reconcile().word_1a4, 0);
                let words = current.words();
                assert_eq!(words.body.contact.landing.entry.word_134, 7);
                assert_eq!(words.body.contact.landing.entry.word_138, 3);
                assert_eq!(words.body.contact.landing.position.y, 4 * ONE);
                if action_pose {
                    assert_eq!(words.body.contact.landing.entry.word_8c, 0x67);
                    assert_eq!(words.body.contact.landing.position.x, 4 * ONE);
                    assert_eq!(words.provider.current.resource_8, 0x18);
                    assert_eq!(words.provider.current.phase_c, phase_after_prefix);
                } else {
                    assert_eq!(words.body.contact.landing.entry.word_8c, 0x66);
                    assert_eq!(words.body.contact.landing.position.x, 4 * ONE + ONE / 2);
                    assert_eq!(words.provider.current.resource_8, 0x25);
                    assert_eq!(words.provider.current.phase_c, 0);
                }
                suffix_snapshot = Some(*current);
            })
            .unwrap();
        assert_eq!(suffix_snapshot, Some(observed));
        assert_eq!(observed, reference);
        assert_eq!(observed_random, reference_random);
        assert_eq!(
            observed.movement().requests(),
            reference.movement().requests()
        );
        assert_eq!(observed.health_requests(), reference.health_requests());
        let mut expected_bytes = [0; SESSION_BYTES];
        let mut observed_bytes = [0; SESSION_BYTES];
        let expected_len = reference.encode_canonical(&mut expected_bytes).unwrap();
        let observed_len = observed.encode_canonical(&mut observed_bytes).unwrap();
        assert_eq!(observed_len, expected_len);
        assert_eq!(
            &observed_bytes[..observed_len],
            &expected_bytes[..expected_len]
        );
    }
}

#[test]
fn failed_finish_keeps_actor_requests_and_random_and_never_reports_a_suffix() {
    let rows = floor_rows();
    let terrain = floor(&rows);
    let mut prefixed = actor(4 * ONE, 7);
    // An inactive real7c principal reaches recovery74 and its voice draw.
    // Missing checked entry metadata rejects that finish after the staged draw;
    // the old and observed APIs must retain the same actor and external RNG.
    prefixed.movement.words.body.contact.landing.entry.word_8c = 0x7c;
    prefixed.movement.words.body.contact.landing.entry.word_210 = 1;
    prefixed.advance_match_prefix(terrain).unwrap();
    prefixed.movement.resources = MovementResources::new(&[]).unwrap();
    let initial = prefixed;
    let mut reference = initial;
    let mut observed = initial;
    let mut reference_random = GameRandomStreams::from_states(RNG);
    let mut observed_random = reference_random;
    let before_random = observed_random;
    let expected = reference.finish_match_control_observed(terrain, &mut reference_random, |_| {});
    let mut called = false;
    let result = observed.finish_match_control_observed(terrain, &mut observed_random, |_| {
        called = true;
    });
    assert!(expected.is_err());
    assert_eq!(result, expected);
    assert!(!called);
    assert_eq!(reference, initial);
    assert_eq!(observed, initial);
    assert_eq!(reference_random, before_random);
    assert_eq!(observed_random, before_random);
    assert_eq!(
        observed.movement().requests(),
        initial.movement().requests()
    );
    assert_eq!(observed.health_requests(), initial.health_requests());
}
