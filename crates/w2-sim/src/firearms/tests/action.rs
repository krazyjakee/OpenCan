use super::*;

fn sequence(profile: FirearmProfile, action: &mut FirearmAction) -> ([i32; 255], usize, i32) {
    assert!(action.begin(profile));
    let mut resource = if profile.id == FirearmId::Shotgun {
        0x18c
    } else {
        profile.aim_resource()
    };
    let mut fired = [0; 255];
    let mut count = 0;
    for tick in 1..=20000 {
        match action.control(profile, resource, true) {
            FirearmControl::Reloaded => resource = profile.aim_resource(),
            FirearmControl::Before => {
                resource = if profile.id == FirearmId::Shotgun {
                    0x18c
                } else {
                    profile.aim_resource()
                }
            }
            FirearmControl::Fire => {
                assert_eq!(action.shot as usize, count + 1);
                fired[count] = tick;
                count += 1;
                action.shot_dispatched(profile, true);
                resource = profile.after_resource();
            }
            FirearmControl::Aiming | FirearmControl::Retired => return (fired, count, tick),
            _ => {}
        }
    }
    panic!("checked firearm continuation failed to finish")
}

#[test]
fn automatic_bursts_retain_original_old_zero_delays_and_twenty_ms_repeat_clock() {
    for (id, expected_count, first, stride, retired) in [
        (FirearmId::Handgun, 3, 2, 30, 66),
        (FirearmId::Uzi, 10, 2, 6, 60),
        (FirearmId::Minigun, 20, 2, 4, 80),
    ] {
        let profile = FirearmProfile::initialized(id);
        let mut action = FirearmAction::default();
        let (fired, count, finished) = sequence(profile, &mut action);
        assert_eq!(count, expected_count);
        for (ordinal, tick) in fired[..count].iter().enumerate() {
            assert_eq!(*tick, first + ordinal as i32 * stride);
        }
        assert_eq!(finished, retired);
        assert_eq!(action.actions_used, 1);
        assert_eq!(action.phase, FirearmPhase::Retired);
        assert!(!action.begin(profile));
    }
}

#[test]
fn shotgun_retains_manual_budget_between_two_full_reload_fire_return_sequences() {
    let profile = FirearmProfile::initialized(FirearmId::Shotgun);
    let mut action = FirearmAction::default();
    assert!(action.can_change_weapon());
    let (fired, count, finished) = sequence(profile, &mut action);
    assert_eq!((&fired[..count], finished), (&[46][..], 58));
    assert_eq!(
        (action.actions_used, action.phase),
        (1, FirearmPhase::Aiming)
    );
    assert!(
        !action.can_change_weapon(),
        "the first shotgun shot locks the retained selection"
    );
    let (fired, count, finished) = sequence(profile, &mut action);
    assert_eq!((&fired[..count], finished), (&[46][..], 58));
    assert_eq!(
        (action.actions_used, action.phase),
        (2, FirearmPhase::Retired)
    );
    assert!(!action.begin(profile));
}

#[test]
fn interruption_in_every_burst_phase_cannot_schedule_a_later_shot_or_overwrite_hit_mode() {
    let profile = FirearmProfile::initialized(FirearmId::Minigun);
    for phase in [
        FirearmPhase::Before,
        FirearmPhase::After,
        FirearmPhase::Finishing,
    ] {
        let mut action = FirearmAction {
            phase,
            actions_used: 1,
            shot: 4,
            shots: 20,
            remaining: 0,
            repeat_remaining_ms: 0,
        };
        action.interrupt();
        for _ in 0..200 {
            assert_eq!(
                action.control(profile, profile.after_resource(), false),
                FirearmControl::None
            );
        }
        assert_eq!(
            (action.shot, action.actions_used, action.phase),
            (4, 1, FirearmPhase::Retired)
        );
    }
    let mut action = FirearmAction::default();
    assert!(action.begin(profile));
    action.shot_dispatched(profile, false);
    assert_eq!(action.phase, FirearmPhase::Retired);
}

#[test]
fn settings_are_checked_before_any_action_and_full_discriminators_do_not_alias() {
    for id in FirearmId::ALL {
        let profile = FirearmProfile::initialized(id);
        assert_eq!(profile.checked(id.discriminators()), Ok(profile));
        assert_eq!(
            profile.checked([1, id.kind(), 0x10001]),
            Err(FirearmProfileError::Discriminators)
        );
        assert_eq!(
            FirearmProfile {
                shots: 0,
                ..profile
            }
            .checked(id.discriminators()),
            Err(FirearmProfileError::ShotCount)
        );
        for damage in [75, 100, 200] {
            let high = FirearmProfile { damage, ..profile };
            assert_eq!(high.checked(id.discriminators()), Ok(high));
        }
        for damage in [-1, 201] {
            assert_eq!(
                FirearmProfile { damage, ..profile }.checked(id.discriminators()),
                Err(FirearmProfileError::Damage)
            );
        }
    }
}
