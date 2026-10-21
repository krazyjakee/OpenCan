//! 47510f..475261 applies these descriptor members after the ordinary OPT
//! projection. Object-relative offsets include the original 0x1c GAME prefix.
use crate::StringErr;
use w2_formats::option_rules::ImportedOptions;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionOverrides {
    raw: [i32; 16],
}

impl MissionOverrides {
    /// Supported normal runtime domains. This is explicit admission, not a
    /// claim that the unchecked original descriptor parser enforced ranges.
    pub fn checked(raw: [i32; 16]) -> Result<Self, String> {
        for index in [3, 4, 5, 10, 11, 13, 15] {
            if !matches!(raw[index], 0 | 1) {
                return Err(format!(
                    "Mission descriptor word{index} needs a checked 0/1 profile."
                ));
            }
        }
        for index in [6, 7] {
            if !(1..=8).contains(&raw[index]) {
                return Err(format!(
                    "Mission descriptor word{index} needs one through eight worms."
                ));
            }
        }
        for index in [8, 9] {
            if !(1..=200).contains(&raw[index]) {
                return Err(format!(
                    "Mission descriptor word{index} has unsupported initial health."
                ));
            }
        }
        if !(0..=30).contains(&raw[0])
            || !(15..=90).contains(&raw[1])
            || !(0..=8).contains(&raw[2])
            || !(0..=100).contains(&raw[12])
            || !(0..=32).contains(&raw[14])
        {
            return Err(
                "Mission descriptor has an unsupported timer, hazard or crate profile.".to_owned(),
            );
        }
        Ok(Self { raw })
    }

    pub fn counts(&self) -> [u8; 2] {
        [self.raw[6] as u8, self.raw[7] as u8]
    }
    pub fn health(&self) -> [u16; 2] {
        [self.raw[8] as u16, self.raw[9] as u16]
    }
    pub fn first_team(&self) -> u8 {
        u8::from(self.raw[5] != 0)
    }

    /// Mission boobytraps stores the literal low byte. In contrast, the
    /// ordinary OPT26 checkbox multiplies by20; do not reuse that conversion.
    pub fn booby_word(&self) -> u8 {
        self.raw[11] as u8
    }

    /// An explicit derived ordinary rule input. The immutable bundle retains
    /// the original OPT and DAT separately. The mission factory consumes the
    /// raw booby byte and per-team health after ordinary preparation.
    pub fn projected_options(&self, source: &ImportedOptions) -> Result<ImportedOptions, String> {
        let mut bytes = source.frontend_bytes().string_err()?;
        for (word, value) in [
            (0, self.raw[0]),
            (1, self.raw[1]),
            (4, self.raw[2]),
            (19, if self.raw[3] == 0 { 0 } else { 2 }),
            (29, self.raw[4]),
            (27, self.raw[10]),
            (26, self.raw[11]),
            (23, self.raw[12]),
            (16, self.raw[13]),
            (15, self.raw[14]),
            (31, self.raw[15]),
        ] {
            bytes[7 + word * 4..11 + word * 4].copy_from_slice(&value.to_le_bytes());
        }
        let projected = ImportedOptions::parse(&bytes).string_err()?;
        projected.validated().string_err()?;
        Ok(projected)
    }
}
