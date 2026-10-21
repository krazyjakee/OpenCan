//! A single existing replay action for the bounded session command channel.
//! No new opcode, log format or simulation rule is introduced here.
use super::*;

impl Action {
    pub const MAX_PACKET_BYTES: usize = 17;
    pub fn encode_packet(self) -> Result<Vec<u8>, ReplayError> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(1 + self.argument_len())
            .map_err(|_| ReplayError::Allocation)?;
        self.write(&mut bytes);
        // Public enum values such as Classic(255) still require validation.
        Self::decode_packet(&bytes)?;
        Ok(bytes)
    }
    pub fn decode_packet(bytes: &[u8]) -> Result<Self, ReplayError> {
        limit(bytes.len(), Self::MAX_PACKET_BYTES)?;
        let mut reader = Reader::new(bytes);
        let action = Self::read(&mut reader)?;
        reader.end()?;
        Ok(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standalone_actions_reuse_existing_tags_and_refuse_malformed_or_trailing_bytes() {
        for action in [
            Action::Press(Control::WalkLeft),
            Action::Release(Control::Fire),
            Action::Cancel,
            Action::SelectWeapon(48),
            Action::SetTarget {
                owner: [6, 7],
                position: [i32::MIN, i32::MAX],
            },
            Action::SetBounce(true),
            Action::Classic(22),
            Action::EnvironmentBase(Some([-1, 2])),
        ] {
            let bytes = action.encode_packet().unwrap();
            assert_eq!(Action::decode_packet(&bytes).unwrap(), action);
            for end in 0..bytes.len() {
                assert!(Action::decode_packet(&bytes[..end]).is_err());
            }
            let mut trailing = bytes;
            trailing.push(0);
            assert!(Action::decode_packet(&trailing).is_err());
        }
        assert_eq!(
            Action::Press(Control::WalkRight).encode_packet().unwrap(),
            [1, 1]
        );
        assert!(Action::Classic(23).encode_packet().is_err());
        assert!(Action::decode_packet(&[15, 2]).is_err());
        assert!(Action::decode_packet(&[0; 18]).is_err());
    }
}
