//! Bounded mission DAT import. Values retain the frontend's three-byte slice
//! and decimal conversion; game rule units and defaults belong to the consumer.

pub const MAX_DESCRIPTOR_BYTES: usize = 1023;
pub const FIELD_NAMES: [&str; 16] = [
    "round_time",
    "turn_time",
    "mine_count",
    "Worm_select",
    "Artillery",
    "Force_Player_first",
    "Human_worms",
    "Cpu_worms",
    "Human_energy",
    "Cpu_energy",
    "secret_wep",
    "boobytraps",
    "Crate_drops",
    "Energy_reduce",
    "Water_rise",
    "Oildrums",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DescriptorError {
    Size,
    Encoding,
    MissingField(&'static str),
    DuplicateField(&'static str),
    InvalidField(&'static str),
    UnknownRecord,
}

debug_error!(DescriptorError, "unsupported mission descriptor");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionDescriptor<'a> {
    bytes: &'a [u8],
    values: [i32; 16],
}

impl<'a> MissionDescriptor<'a> {
    /// Safe supported ASCII assignment profile. Reject ambiguous/missing fields
    /// instead of reproducing the native substring search's unsafe fallback.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, DescriptorError> {
        if bytes.is_empty() || bytes.len() > MAX_DESCRIPTOR_BYTES {
            return Err(DescriptorError::Size);
        }
        if !bytes.is_ascii()
            || bytes
                .iter()
                .any(|b| *b == 0 || (*b < 32 && !b"\r\n\t".contains(b)))
        {
            return Err(DescriptorError::Encoding);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| DescriptorError::Encoding)?;
        let mut values = [0; 16];
        let mut seen = [false; 16];
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || (line.starts_with("*/") && line.ends_with("/*")) {
                continue;
            }
            let (key, tail) = line.split_once('=').ok_or(DescriptorError::UnknownRecord)?;
            let index = FIELD_NAMES
                .iter()
                .position(|name| *name == key)
                .ok_or(DescriptorError::UnknownRecord)?;
            if seen[index] {
                return Err(DescriptorError::DuplicateField(FIELD_NAMES[index]));
            }
            let number = tail
                .split_once("*\\")
                .map_or(tail, |(number, _)| number)
                .trim();
            // ASCII decimal values outside this profile remain unsupported;
            // exact conversion of the original first three bytes follows below.
            if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
                return Err(DescriptorError::InvalidField(FIELD_NAMES[index]));
            }
            if let Some((_, annotation)) = tail.split_once("*\\")
                && !annotation.trim_end().ends_with("\\*")
            {
                return Err(DescriptorError::InvalidField(FIELD_NAMES[index]));
            }
            let slice = &tail.as_bytes()[..tail.len().min(3)];
            values[index] = decimal_slice(slice);
            seen[index] = true;
        }
        for (index, present) in seen.into_iter().enumerate() {
            if !present {
                return Err(DescriptorError::MissingField(FIELD_NAMES[index]));
            }
        }
        Ok(Self { bytes, values })
    }

    pub fn raw_bytes(&self) -> &'a [u8] {
        self.bytes
    }
    pub fn values(&self) -> &[i32; 16] {
        &self.values
    }
    pub fn value(&self, name: &str) -> Option<i32> {
        FIELD_NAMES
            .iter()
            .position(|key| *key == name)
            .map(|index| self.values[index])
    }
}

fn decimal_slice(bytes: &[u8]) -> i32 {
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    let mut value = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        value = value * 10 + i32::from(bytes[index] - b'0');
        index += 1;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut text = String::from("*/ synthetic /*\r\n\r\n");
        for (index, key) in FIELD_NAMES.iter().enumerate() {
            text.push_str(&format!("{key}={index:03}\t*\\ synthetic \\*\r\n"));
        }
        text.into_bytes()
    }

    #[test]
    fn imports_all_fields_without_scaling_and_borrows_source() {
        let bytes = fixture();
        let descriptor = MissionDescriptor::parse(&bytes).unwrap();
        assert_eq!(descriptor.raw_bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(
            descriptor.values(),
            &std::array::from_fn(|index| index as i32)
        );
        assert_eq!(descriptor.value("Worm_select"), Some(3));
        assert_eq!(descriptor.value("worm_select"), None);
    }

    #[test]
    fn preserves_three_byte_conversion_including_padding_and_long_digits() {
        let text = String::from_utf8(fixture())
            .unwrap()
            .replace("round_time=000", "round_time=1234")
            .replace("turn_time=001", "turn_time=\t 9")
            .replace("mine_count=002", "mine_count=  88");
        let result = MissionDescriptor::parse(text.as_bytes()).unwrap();
        assert_eq!(&result.values()[..3], &[123, 9, 8]);
    }

    #[test]
    fn rejects_missing_duplicate_case_variant_and_invalid_numeric_records() {
        let text = String::from_utf8(fixture()).unwrap();
        for bad in [
            text.replace("round_time", "Round_time"),
            text.replace("round_time=000", "round_time=no"),
            text.replace("round_time=000", "round_time=-01"),
            format!("{text}round_time=001\n"),
            text.lines().skip(3).collect::<Vec<_>>().join("\n"),
            text.replace("\\*", "unfinished"),
        ] {
            assert!(MissionDescriptor::parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn rejects_non_text_dat_controls_and_byte_budget() {
        for bad in [
            b"GAME\0".to_vec(),
            b"IMG\x1a".to_vec(),
            vec![0xff; 20],
            vec![b'x'; 1024],
            vec![],
        ] {
            assert!(MissionDescriptor::parse(&bad).is_err());
        }
    }
}
