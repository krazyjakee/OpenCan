use super::*;

#[test]
fn bounce_wire_additions_leave_existing_codes_and_frame_lengths_unchanged() {
    let existing = [
        Control::WalkLeft,
        Control::WalkRight,
        Control::Jump,
        Control::Backflip,
        Control::AimUp,
        Control::AimDown,
        Control::PreviousWeapon,
        Control::NextWeapon,
        Control::Fuse,
        Control::Fire,
        Control::Skip,
        Control::Pause,
    ];
    for (tag, control) in existing.into_iter().enumerate() {
        assert_eq!(control as u8, tag as u8);
        assert_eq!(Control::try_from(tag as u8), Ok(control));
    }
    for (action, expected) in [
        (Action::SetBounce(false), [15, 0]),
        (Action::SetBounce(true), [15, 1]),
        (Action::Press(Control::LowBounce), [1, 12]),
        (Action::Press(Control::HighBounce), [1, 13]),
        (Action::Release(Control::LowBounce), [2, 12]),
        (Action::Release(Control::HighBounce), [2, 13]),
    ] {
        let mut bytes = Vec::new();
        action.write(&mut bytes);
        assert_eq!(bytes, expected);
        let mut reader = Reader::new(&bytes);
        assert_eq!(Action::read(&mut reader), Ok(action));
        reader.end().unwrap();
        let command = AcceptedCommand {
            tick: 0,
            receipt: 1,
            input_ordinal: Some(3),
            epoch: 4,
            action,
        };
        assert_eq!(command.payload_len(), 35);
    }
}

#[test]
fn malformed_bounce_boolean_truncation_and_unknown_control_cannot_become_a_fire_action() {
    for bytes in [
        &[15][..],
        &[15, 2][..],
        &[15, 255][..],
        &[1, 14][..],
        &[2, 255][..],
    ] {
        assert!(Action::read(&mut Reader::new(bytes)).is_err());
    }
    let mut old = Vec::new();
    Action::CycleFuse.write(&mut old);
    assert_eq!(old, [7]);
    old.clear();
    Action::BeginCharge.write(&mut old);
    assert_eq!(old, [8]);
    old.clear();
    Action::ReleaseFire.write(&mut old);
    assert_eq!(old, [9]);
}
