#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RopeDetachOutcome {
    NotHandled,
    Unchanged,
    Detached,
}

pub trait RopeDetachHost {
    type Error;
    fn mode(&self) -> Result<u32, Self::Error>;
    fn input_gate_9d3a(&self) -> Result<u8, Self::Error>;
    fn override_ec(&mut self) -> Result<u32, Self::Error>;
    fn byte_9d1d(&self) -> Result<u8, Self::Error>;
    fn write_154(&mut self, value: u32) -> Result<(), Self::Error>;
    fn enter_72(&mut self) -> Result<(), Self::Error>;
    fn write_238(&mut self, value: i32) -> Result<(), Self::Error>;
}

///Cached41a9a0 event405, exact41b41b..438 and41b55f..5a7. The caller
///supplies the104 virtual angle captured at event start, before common input
///reset/entry work. Mode72 is entered BEFORE writing238. No input260, selected
///descriptor or remaining-shot test is added; no velocity or RNG is changed.
///406 on78 has no detach branch. Other families retain their own consumers.
pub fn detach_rope<H: RopeDetachHost>(
    host: &mut H,
    tag: u32,
    angle_at_event_start: i32,
) -> Result<RopeDetachOutcome, H::Error> {
    if !matches!(tag, 0x405 | 0x406) || host.mode()? != 0x78 {
        return Ok(RopeDetachOutcome::NotHandled);
    }
    if tag == 0x406 {
        return Ok(RopeDetachOutcome::Unchanged);
    }
    if host.input_gate_9d3a()? != 0 && host.override_ec()? == 0 {
        return Ok(RopeDetachOutcome::Unchanged);
    }
    let byte = host.byte_9d1d()?;
    host.write_154(u32::from(byte))?;
    host.enter_72()?;
    let phase = (angle_at_event_start.wrapping_add(0x8000) & 0xffff).clamp(0x6666, 0x9999);
    host.write_238(phase)?;
    Ok(RopeDetachOutcome::Detached)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Trace;
    struct Host {
        mode: u32,
        gate: u8,
        ec: u32,
        byte: u8,
        calls: Trace<u32, 6>,
        fail_entry: bool,
    }
    impl Host {
        fn new() -> Self {
            Self {
                mode: 0x78,
                gate: 0,
                ec: 0,
                byte: 255,
                calls: Trace::new(),
                fail_entry: false,
            }
        }
    }
    impl RopeDetachHost for Host {
        type Error = &'static str;
        fn mode(&self) -> Result<u32, Self::Error> {
            Ok(self.mode)
        }
        fn input_gate_9d3a(&self) -> Result<u8, Self::Error> {
            Ok(self.gate)
        }
        fn override_ec(&mut self) -> Result<u32, Self::Error> {
            self.calls.push(0xec);
            Ok(self.ec)
        }
        fn byte_9d1d(&self) -> Result<u8, Self::Error> {
            Ok(self.byte)
        }
        fn write_154(&mut self, value: u32) -> Result<(), Self::Error> {
            self.calls.push(0x154);
            self.calls.push(value);
            Ok(())
        }
        fn enter_72(&mut self) -> Result<(), Self::Error> {
            self.calls.push(0x72);
            if self.fail_entry {
                Err("entry")
            } else {
                self.mode = 0x72;
                Ok(())
            }
        }
        fn write_238(&mut self, value: i32) -> Result<(), Self::Error> {
            self.calls.push(0x238);
            self.calls.push(value as u32);
            Ok(())
        }
    }
    #[test]
    fn jump_detach_zero_extends_exit_byte_and_enters72_before_event_start_angle_clamp() {
        for (angle, expected) in [
            (i32::MIN, 0x8000),
            (-1, 0x7fff),
            (0, 0x8000),
            (0x1999, 0x9999),
            (0x2000, 0x9999),
            (0x8000, 0x6666),
            (i32::MAX, 0x7fff),
        ] {
            for byte in [0, 127, 128, 255] {
                let mut host = Host::new();
                host.byte = byte;
                assert_eq!(
                    detach_rope(&mut host, 0x405, angle),
                    Ok(RopeDetachOutcome::Detached)
                );
                assert_eq!(host.calls, [0x154, u32::from(byte), 0x72, 0x238, expected]);
            }
        }
    }
    #[test]
    fn actual_gate_override_and_tag_guards_do_not_invent_fire_or_stock_conditions() {
        for gate in [0, 1, 255] {
            for ec in [0, 1, u32::MAX] {
                let mut host = Host::new();
                host.gate = gate;
                host.ec = ec;
                let outcome = detach_rope(&mut host, 0x405, 0).unwrap();
                assert_eq!(
                    outcome,
                    if gate == 0 || ec != 0 {
                        RopeDetachOutcome::Detached
                    } else {
                        RopeDetachOutcome::Unchanged
                    }
                );
                assert_eq!(host.calls.contains(&0xec), gate != 0);
            }
        }
        for mode in [0x65, 0x70, 0x72, 0x79, 0x7a, 0x10078] {
            let mut host = Host::new();
            host.mode = mode;
            assert_eq!(
                detach_rope(&mut host, 0x405, 0),
                Ok(RopeDetachOutcome::NotHandled)
            );
            assert!(host.calls.is_empty());
        }
        let mut host = Host::new();
        assert_eq!(
            detach_rope(&mut host, 0x406, 0),
            Ok(RopeDetachOutcome::Unchanged)
        );
        assert!(host.calls.is_empty());
    }
    #[test]
    fn failed_common_entry_does_not_publish238_and_requires_outer_actor_rollback() {
        let mut host = Host::new();
        host.fail_entry = true;
        assert_eq!(detach_rope(&mut host, 0x405, 0), Err("entry"));
        assert_eq!(host.calls, [0x154, 255, 0x72]);
    }
}
