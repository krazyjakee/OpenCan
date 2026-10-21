use super::*;
use alloc::vec;

#[test]
fn surrender_has_its_own_zero_argument_tag_and_preserves_all_previous_command_tags() {
    let cases = [
        (Action::Cancel, vec![3]),
        (Action::SelectWeapon(5), vec![4, 5, 0, 0, 0]),
        (Action::AimUp, vec![5]),
        (Action::AimDown, vec![6]),
        (Action::CycleFuse, vec![7]),
        (Action::BeginCharge, vec![8]),
        (Action::ReleaseFire, vec![9]),
        (Action::SetPaused(true), vec![10, 1]),
        (Action::Skip, vec![11]),
        (
            Action::SetTarget {
                owner: [1, 2],
                position: [3, 4],
            },
            vec![12, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0],
        ),
        (Action::SetStrikeDirection(-1), vec![13, 255, 255, 255, 255]),
        (Action::SetGirderVariant(2), vec![14, 2, 0, 0, 0]),
        (Action::SetBounce(true), vec![15, 1]),
        (Action::Surrender, vec![16]),
    ];
    for (action, expected) in cases {
        let mut bytes = Vec::new();
        action.write(&mut bytes);
        assert_eq!(bytes, expected);
        let mut reader = Reader::new(&bytes);
        assert_eq!(Action::read(&mut reader), Ok(action));
        reader.end().unwrap();
    }
    let command = AcceptedCommand {
        tick: 7,
        receipt: 9,
        input_ordinal: None,
        epoch: 2,
        action: Action::Surrender,
    };
    assert_eq!(command.payload_len(), 26);
    assert_eq!(
        AcceptedCommand {
            input_ordinal: Some(11),
            ..command
        }
        .payload_len(),
        34
    );
    assert_eq!(
        Action::read(&mut Reader::new(&[23])),
        Err(ReplayError::InvalidTag(23))
    );
    let mut trailing = Reader::new(&[16, 0]);
    assert_eq!(Action::read(&mut trailing), Ok(Action::Surrender));
    assert!(trailing.end().is_err());
}
