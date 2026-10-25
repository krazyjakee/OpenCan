use super::*;

#[test]
fn classic_codes_preserve_exact_framing_and_reject_unknown_gestures() {
    for code in 0..=22 {
        let mut bytes = Vec::new();
        Action::Classic(code).write(&mut bytes);
        assert_eq!(bytes, [21, code]);
        let mut reader = Reader::new(&bytes);
        assert_eq!(Action::read(&mut reader), Ok(Action::Classic(code)));
        reader.end().unwrap();
        bytes.push(0);
        let mut reader = Reader::new(&bytes);
        Action::read(&mut reader).unwrap();
        assert!(reader.end().is_err());
    }
    for code in 23..=u8::MAX {
        assert_eq!(
            Action::read(&mut Reader::new(&[21, code])),
            Err(ReplayError::InvalidTag(code))
        );
    }
    assert!(Action::read(&mut Reader::new(&[21])).is_err());
    assert_eq!(
        Action::read(&mut Reader::new(&[24])),
        Err(ReplayError::InvalidTag(24))
    );
}
