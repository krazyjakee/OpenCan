use super::*;
use alloc::vec;

#[test]
fn confirmed_match_menu_actions_have_distinct_zero_argument_tags() {
    for (action, tag) in [
        (Action::ForceDraw, 18),
        (Action::RequestSuddenDeath, 19),
        (Action::CycleWorm, 20),
    ] {
        let mut bytes = Vec::new();
        action.write(&mut bytes);
        assert_eq!(bytes, vec![tag]);
        let mut reader = Reader::new(&bytes);
        assert_eq!(Action::read(&mut reader), Ok(action));
        reader.end().unwrap();
        let trailing_bytes = [tag, 0];
        let mut trailing = Reader::new(&trailing_bytes);
        Action::read(&mut trailing).unwrap();
        assert!(trailing.end().is_err());
    }
    assert_eq!(
        Action::read(&mut Reader::new(&[23])),
        Err(ReplayError::InvalidTag(23))
    );
}
