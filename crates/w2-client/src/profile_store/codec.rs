use super::*;

const MAGIC: &[u8; 8] = b"W2SETUP\0";
/// Native header and the newest version this build writes; a stored record
/// with a newer version is kept rather than replaced (REL-05).
pub(super) const NATIVE_HEADER: ([u8; 8], u32) = (*MAGIC, 3);
fn field(output: &mut Vec<u8>, value: &[u8]) -> Result<(), String> {
    let length = u32::try_from(value.len()).map_err(|_| "Profile field is too large.")?;
    if output.len().saturating_add(value.len()).saturating_add(4) > MAX_PROFILE_BYTES {
        return Err("Saved setup exceeds the one-MiB storage limit.".to_owned());
    }
    output.extend_from_slice(&length.to_le_bytes());
    output.extend_from_slice(value);
    Ok(())
}
pub(super) fn encode(profile: &UserProfile) -> Result<Vec<u8>, String> {
    profile.validate()?;
    let mut output = MAGIC.to_vec();
    output.extend_from_slice(&3_u32.to_le_bytes());
    field(&mut output, profile.data_root.as_bytes())?;
    for path in &profile.paths {
        field(&mut output, path.as_bytes())?;
    }
    field(&mut output, profile.seed.as_bytes())?;
    field(&mut output, profile.notes.as_bytes())?;
    field(&mut output, profile.preview_entry.as_bytes())?;
    output.push(profile.landscape_slot);
    output.extend_from_slice(&profile.text_percent.to_le_bytes());
    output.extend_from_slice(&profile.choices);
    for selector in profile.selectors {
        output.extend_from_slice(&selector.to_le_bytes());
    }
    for value in [
        &profile.teams,
        &profile.options,
        &profile.weapons,
        &profile.setup,
    ] {
        field(&mut output, value.as_deref().unwrap_or_default())?;
    }
    Ok(output)
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn bytes(&mut self, length: usize) -> Result<&'a [u8], String> {
        if length > self.0.len() {
            return Err("Saved setup is truncated.".to_owned());
        }
        let (value, rest) = self.0.split_at(length);
        self.0 = rest;
        Ok(value)
    }
    fn field(&mut self, maximum: usize) -> Result<&'a [u8], String> {
        let length = u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()) as usize;
        if length > maximum {
            return Err("Saved setup has an oversized field.".to_owned());
        }
        self.bytes(length)
    }
    fn text(&mut self, maximum: usize) -> Result<String, String> {
        String::from_utf8(self.field(maximum)?.to_vec())
            .map_err(|_| "Saved setup text is not UTF-8.".to_owned())
    }
}

pub(super) fn decode(bytes: &[u8]) -> Result<(UserProfile, bool), String> {
    if bytes.len() > MAX_PROFILE_BYTES {
        return Err("Saved setup exceeds the one-MiB storage limit.".to_owned());
    }
    let mut input = Reader(bytes);
    if input.bytes(8)? != MAGIC {
        return Err("Unrecognized saved setup header.".to_owned());
    }
    let version = u32::from_le_bytes(input.bytes(4)?.try_into().unwrap());
    if !matches!(version, 1..=3) {
        return Err("Saved setup uses an unsupported version.".to_owned());
    }
    let data_root = input.text(4096)?;
    let mut paths = std::array::from_fn(|_| String::new());
    for path in &mut paths {
        *path = input.text(4096)?;
    }
    let seed = input.text(10)?;
    let notes = input.text(2048)?;
    let preview_entry = input.text(w2_formats::archive::MAX_NAME_BYTES)?;
    let landscape_slot = input.bytes(1)?[0];
    let text_percent = u16::from_le_bytes(input.bytes(2)?.try_into().unwrap());
    let choices = if version == 3 {
        input.bytes(9)?.try_into().unwrap()
    } else {
        let old: [u8; 5] = input.bytes(5)?.try_into().unwrap();
        // Preserve the legacy field domain as well as its byte interpretation.
        // A new incomplete six-team draft is represented only by version3.
        if !(1..=8).contains(&old[0])
            || !(1..=8).contains(&old[1])
            || !(1..=2).contains(&old[2])
            || !(1..=5).contains(&old[4])
        {
            return Err("Saved setup has invalid or oversized profile fields.".to_owned());
        }
        [old[0], old[1], 0, 0, 0, 0, old[2], old[3], old[4]]
    };
    let mut selectors = [-1; 6];
    for selector in &mut selectors {
        *selector = i32::from_le_bytes(input.bytes(4)?.try_into().unwrap());
    }
    let mut content: [Option<Vec<u8>>; 4] = [None, None, None, None];
    if version >= 2 {
        for value in &mut content {
            let bytes = input.field(MAX_PROFILE_BYTES)?;
            *value = (!bytes.is_empty()).then(|| bytes.to_vec());
        }
    }
    if !input.0.is_empty() {
        return Err("Saved setup has trailing data.".to_owned());
    }
    let [teams, options, weapons, setup] = content;
    let profile = UserProfile {
        data_root,
        paths,
        seed,
        notes,
        preview_entry,
        landscape_slot,
        text_percent,
        choices,
        selectors,
        teams,
        options,
        weapons,
        setup,
    };
    if version == 1 {
        profile.validate_fields()?;
    } else {
        profile.validate()?;
    }
    // This flag denotes the old selection-only manifest, not every older wire
    // version: v2 still has its applied GAME/content provenance after padding.
    Ok((profile, version == 1))
}
