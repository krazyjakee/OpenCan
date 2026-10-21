use super::*;

#[test]
fn cheat_activation_carries_one_validated_code_byte() {
    for code in 1..=7 {
        let action = Action::ActivateCheat(code);
        let mut encoded = Vec::new();
        action.write(&mut encoded);
        assert_eq!(encoded, [22, code]);
        let mut reader = Reader::new(&encoded);
        assert_eq!(Action::read(&mut reader), Ok(action));
        reader.end().unwrap();
        assert_eq!(Action::decode_packet(&encoded), Ok(action));
        assert_eq!(action.encode_packet().unwrap(), encoded);
    }
    for code in [0, 8, u8::MAX] {
        assert_eq!(
            Action::read(&mut Reader::new(&[22, code])),
            Err(ReplayError::InvalidTag(code))
        );
        assert!(Action::ActivateCheat(code).encode_packet().is_err());
    }
    assert!(Action::read(&mut Reader::new(&[22])).is_err());
    let mut trailing = Reader::new(&[22, 4, 0]);
    assert_eq!(Action::read(&mut trailing), Ok(Action::ActivateCheat(4)));
    assert!(trailing.end().is_err());
}
