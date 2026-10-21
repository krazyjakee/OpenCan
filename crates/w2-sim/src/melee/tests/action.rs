use super::*;

#[test]
fn melee_before_waits_for_animation_then_uses_previous_value_countdown() {
    for id in [MeleeId::FirePunch, MeleeId::DragonBall, MeleeId::Prod] {
        let mut action = MeleeAction::default();
        assert!(action.begin(1));
        assert!(!action.can_change_weapon());
        assert_eq!(
            action.control(id, id.before_resource().unwrap(), 0xffff, true, 1),
            MeleeControl::None
        );
        assert_eq!(action.remaining, 1);
        assert_eq!(
            action.control(id, id.before_resource().unwrap(), 0x10000, true, 1),
            MeleeControl::None
        );
        assert_eq!(action.remaining, 0);
        assert_eq!(
            action.control(id, id.before_resource().unwrap(), 0x10000, true, 1),
            MeleeControl::Fire
        );
    }
}

#[test]
fn kamikaze_second_launch_pose_precedes_counter_and_actor_principal() {
    let mut action = MeleeAction::default();
    assert!(action.begin(1));
    assert_eq!(
        action.control(MeleeId::Kamikaze, 0x7b, 0x10000, true, 1),
        MeleeControl::KamikazeLaunchPose
    );
    assert_eq!(action.remaining, 1);
    assert_eq!(
        action.control(MeleeId::Kamikaze, 0x7e, 0xffff, true, 1),
        MeleeControl::None
    );
    assert_eq!(
        action.control(MeleeId::Kamikaze, 0x7e, 0x10000, true, 1),
        MeleeControl::None
    );
    assert_eq!(
        action.control(MeleeId::Kamikaze, 0x7e, 0x10000, true, 1),
        MeleeControl::Fire
    );
    action.dispatched(MeleeProfile::initialized(MeleeId::Kamikaze), 0x6d);
    assert_eq!(action.phase, MeleePhase::Actor);
    assert_eq!(
        action.control(MeleeId::Kamikaze, 0x83, 0x10000, true, 1),
        MeleeControl::None
    );
    action.interrupt();
    assert_eq!(action.phase, MeleePhase::Retired);
}

#[test]
fn bat_holds_aim_then_counts_twenty_five_old_values_before_finishing() {
    let mut action = MeleeAction::default();
    assert!(action.begin(1));
    assert_eq!(
        action.control(MeleeId::BaseballBat, 0x9a, 0x8000, true, 1),
        MeleeControl::None
    );
    assert_eq!(
        action.control(MeleeId::BaseballBat, 0x9a, 0x8000, true, 1),
        MeleeControl::Fire
    );
    action.dispatched(MeleeProfile::initialized(MeleeId::BaseballBat), 0x69);
    for _ in 0..25 {
        assert_eq!(
            action.control(MeleeId::BaseballBat, 0x9d, 0, true, 1),
            MeleeControl::None
        );
    }
    assert_eq!(
        action.control(MeleeId::BaseballBat, 0x9d, 0, true, 1),
        MeleeControl::Finishing
    );
    assert_eq!(
        action.control(MeleeId::BaseballBat, 0x9d, 0, true, 1),
        MeleeControl::Retired
    );
}

#[test]
fn synchronous_dispatch_preserves_actor_mode_and_incoming_hit_interruption() {
    let mut action = MeleeAction::default();
    assert!(action.begin(1));
    action.dispatched(MeleeProfile::initialized(MeleeId::FirePunch), 0x6c);
    assert_eq!(action.phase, MeleePhase::Actor);
    action.actor_finished(MeleeId::FirePunch);
    assert_eq!(
        action.control(MeleeId::FirePunch, 0x153, 0xffff, true, 1),
        MeleeControl::None
    );
    assert_eq!(
        action.control(MeleeId::FirePunch, 0x153, 0x10000, true, 1),
        MeleeControl::Finishing
    );
    let mut interrupted = MeleeAction::default();
    assert!(interrupted.begin(1));
    interrupted.dispatched(MeleeProfile::initialized(MeleeId::BaseballBat), 0x7d);
    assert_eq!(interrupted.phase, MeleePhase::Retired);
}

#[test]
fn prepared_aim_preserves_bat_limits_and_kamikaze_direction_quantization() {
    assert_eq!(MeleeId::BaseballBat.prepared_aim(0), Ok(0x8000));
    assert_eq!(MeleeId::BaseballBat.prepared_aim(0x10000), Ok(0xd800));
    for (aim, expected) in [
        (0x1fff, 0),
        (0x2000, 0x4000),
        (0x5fff, 0x4000),
        (0x6000, 0x8000),
        (0xffff, 0x10000),
    ] {
        assert_eq!(MeleeId::Kamikaze.prepared_aim(aim), Ok(expected));
    }
    assert_eq!(MeleeId::Prod.prepared_aim(-1), Err(ContactError::Aim));
}
