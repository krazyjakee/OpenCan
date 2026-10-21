use super::*;
use alloc::vec;

#[test]
fn explicit_environment_base_tag_retains_all_prior_family_codes_and_exact_framing() {
    for (action, bytes) in [
        (Action::EnvironmentBase(None), vec![17, 0]),
        (
            Action::EnvironmentBase(Some([-256 << 16, 4])),
            vec![17, 1, 0, 0, 0, 255, 4, 0, 0, 0],
        ),
        (Action::Surrender, vec![16]),
        (Action::CycleWorm, vec![20]),
        (Action::SetBounce(true), vec![15, 1]),
    ] {
        let mut encoded = Vec::new();
        action.write(&mut encoded);
        assert_eq!(encoded, bytes);
        let mut reader = Reader::new(&encoded);
        assert_eq!(Action::read(&mut reader), Ok(action));
        reader.end().unwrap();
    }
    let command = AcceptedCommand {
        tick: 7,
        receipt: 9,
        input_ordinal: None,
        epoch: 2,
        action: Action::EnvironmentBase(None),
    };
    assert_eq!(command.payload_len(), 27);
    assert_eq!(
        Action::read(&mut Reader::new(&[23])),
        Err(ReplayError::InvalidTag(23))
    );
    let mut reader = Reader::new(&[17, 0, 0]);
    assert_eq!(Action::read(&mut reader), Ok(Action::EnvironmentBase(None)));
    assert!(
        reader.end().is_err(),
        "base dispatch has no invented duration"
    );
    for bytes in [
        &[17][..],
        &[17, 1][..],
        &[17, 1, 0, 0, 0, 0][..],
        &[17, 2][..],
    ] {
        assert!(Action::read(&mut Reader::new(bytes)).is_err());
    }
}
