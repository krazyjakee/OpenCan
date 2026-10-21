//! Original DAT298 mission labels; selection never grants completion credit.
use super::{MISSION_COUNT, MissionId};
use crate::StringErr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionPasswords {
    labels: [Vec<u8>; MISSION_COUNT as usize],
    display_labels: [Result<String, String>; MISSION_COUNT as usize],
}

impl MissionPasswords {
    ///41f84a supplies the same external resource as terrain label48. The
    ///474f27 caller searches only indices0..44 in order. No difficulty meaning
    ///or plaintext password is inferred from the mission filenames.
    pub fn from_startup_labels(bytes: &[u8]) -> Result<Self, String> {
        let labels = (0..usize::from(MISSION_COUNT))
            .map(|index| crate::frontend_menu::decode_startup_label(bytes, index))
            .collect::<Result<Vec<_>, _>>()?;
        let labels: [Vec<u8>; MISSION_COUNT as usize] =
            labels.try_into().expect("exact45 decoded labels");
        let display_labels = std::array::from_fn(|index| {
            let text = w2_formats::legacy_text::decode_windows1252(&labels[index])
                .map_err(|error| format!("Mission password {}: {error}", index + 1))?;
            if text.chars().any(char::is_control) {
                return Err(format!(
                    "Mission password {} contains a control character; original bytes retained.",
                    index + 1
                ));
            }
            Ok(text)
        });
        Ok(Self {
            labels,
            display_labels,
        })
    }

    ///474f27 compares through `_mbsicmp` (4985f0), which falls back to
    ///`_stricmp` without a multibyte code page: ASCII letters match in either
    ///case, every other byte exactly. Nothing is trimmed or normalized.
    pub fn lookup(&self, text: &str) -> Result<Option<MissionId>, String> {
        // Each supported byte has at most three UTF-8 bytes. Bound conversion
        // before encoding without rejecting twenty accented source bytes.
        if text.len() > 20 * 3 || text.chars().any(char::is_control) {
            return Err(
                "This password uses unsupported characters or exceeds 20 Windows-1252 bytes."
                    .to_owned(),
            );
        }
        let encoded = w2_formats::legacy_text::encode_windows1252(text).string_err()?;
        if encoded.len() > 20 {
            return Err("This password exceeds 20 Windows-1252 bytes.".to_owned());
        }
        Ok(self
            .labels
            .iter()
            .position(|label| label.eq_ignore_ascii_case(&encoded))
            .map(|index| MissionId::new(index as u8 + 1).expect("bounded native search")))
    }

    pub fn password(&self, mission: MissionId) -> Result<&str, String> {
        self.display_labels[usize::from(mission.value() - 1)]
            .as_deref()
            .map_err(Clone::clone)
    }

    ///Final dialog475539 formats string3020 with label49, or with label45 when
    ///all45 were won in one session without a password (47547f this+a0 == 45).
    pub fn final_code(bytes: &[u8], unbroken: bool) -> Result<String, String> {
        let raw =
            crate::frontend_menu::decode_startup_label(bytes, if unbroken { 45 } else { 49 })?;
        let text = w2_formats::legacy_text::decode_windows1252(&raw)
            .map_err(|error| format!("Final mission code: {error}"))?;
        if text.chars().any(char::is_control) {
            return Err("Final mission code contains a control character.".to_owned());
        }
        Ok(text)
    }
}

///4753e2 counts wins since start or the last password (474f86 clears it).
///Only the next mission in sequence extends the run; anything else restarts it.
pub fn unbroken_wins(previous: u8, won: MissionId) -> u8 {
    if won.value() == previous.saturating_add(1) {
        won.value()
    } else {
        0
    }
}

impl super::MissionResolution {
    ///The accepted objective result selects the next external label. Failure
    ///and final Results reveal no invented successor; this is read-only.
    pub fn unlocked_password<'a>(
        &self,
        passwords: &'a MissionPasswords,
    ) -> Result<Option<&'a str>, String> {
        match self {
            Self::Won {
                next: Some(next), ..
            } => passwords.password(*next).map(Some),
            _ => Ok(None),
        }
    }
}
