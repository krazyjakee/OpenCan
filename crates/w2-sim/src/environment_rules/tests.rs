use super::EnvironmentRules;

#[test]
fn constructor_retains_inactive_sentinels_and_does_not_start_either_request() {
    assert_eq!(
        EnvironmentRules::new(696).words(),
        [696 << 16, 696 << 16, u32::MAX, 0, u32::MAX, 0]
    );
}

#[test]
fn nuclear_request_retains_full_descriptor_mode_and_independent_environment_word() {
    let mut state = EnvironmentRules::new(696);
    state.request_water(377, 64, 10);
    state.request_environment(10);
    assert_eq!(state.words(), [377 << 16, 313 << 16, 0, 10, 0, 10]);
    state.request_water(500, 0x10040, u32::MAX);
    assert_eq!(state.water_target, 436 << 16);
    assert_eq!(state.water_coefficient, u32::MAX);
    assert_eq!(state.environmental_value, 10);
}

#[test]
fn water_clamp_is_signed_after_wrapping_shift_and_not_a_saturating_subtraction() {
    let mut state = EnvironmentRules::new(0);
    for (water, amount, expected) in [
        (5, 10, 0),
        (0, u32::MAX, 1 << 16),
        (0x8000, 0, 0),
        (0x10001, 0, 1 << 16),
    ] {
        state.request_water(water, amount, 1);
        assert_eq!(
            state.water_target, expected,
            "water={water}, amount={amount}"
        );
        assert_eq!(state.water_start, water.wrapping_shl(16));
    }
}

#[test]
fn restarting_one_request_does_not_reset_the_other_progress() {
    let mut state = EnvironmentRules::new(696);
    state.environmental_progress = 123;
    state.environmental_value = 456;
    state.request_water(600, 32, 1);
    assert_eq!(
        (state.environmental_progress, state.environmental_value),
        (123, 456)
    );
    let water = [state.water_start, state.water_target, state.water_progress];
    state.request_environment(u32::MAX);
    assert_eq!(
        [state.water_start, state.water_target, state.water_progress],
        water
    );
    assert_eq!(
        (state.environmental_progress, state.environmental_value),
        (0, u32::MAX)
    );
}
