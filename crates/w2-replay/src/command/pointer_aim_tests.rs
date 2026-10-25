use super::*;

#[test]
fn pointer_aim_carries_one_signed_direction_byte() {
    for direction in [-1_i8, 0, 1] {
        let action = Action::PointerAim(direction);
        let mut encoded = Vec::new();
        action.write(&mut encoded);
        assert_eq!(encoded, [23, direction as u8]);
        let mut reader = Reader::new(&encoded);
        assert_eq!(Action::read(&mut reader), Ok(action));
        reader.end().unwrap();
        assert_eq!(Action::decode_packet(&encoded), Ok(action));
        assert_eq!(action.encode_packet().unwrap(), encoded);
    }
    for direction in [2_i8, -2, i8::MIN, i8::MAX] {
        assert_eq!(
            Action::read(&mut Reader::new(&[23, direction as u8])),
            Err(ReplayError::InvalidTag(direction as u8))
        );
        assert!(Action::PointerAim(direction).encode_packet().is_err());
    }
    assert!(Action::read(&mut Reader::new(&[23])).is_err());
}
