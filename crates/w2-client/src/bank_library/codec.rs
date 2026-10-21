use super::*;
use crate::StringErr;
const MAGIC: &[u8; 8] = b"W2BANKS\0";
/// Native header and the newest version this build writes; a stored record
/// with a newer version is kept rather than replaced (REL-05).
pub(super) const NATIVE_HEADER: ([u8; 8], u32) = (*MAGIC, 1);

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}
fn field(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    if out.len().saturating_add(bytes.len()).saturating_add(12) > MAX_LIBRARY_BYTES {
        return Err("The bank library exceeds 32 MiB.".to_owned());
    }
    let length = u32::try_from(bytes.len()).map_err(|_| "Bank field is too large.")?;
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}
pub(super) fn encode(library: &BankLibrary) -> Result<Vec<u8>, String> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&library.next_id.to_le_bytes());
    out.extend_from_slice(&(library.banks.len() as u16).to_le_bytes());
    for bank in &library.banks {
        out.extend_from_slice(&bank.id.to_le_bytes());
        field(&mut out, bank.name.as_bytes())?;
        field(&mut out, &bank.catalogue_bytes)?;
        out.extend_from_slice(&(bank.phrases.len() as u16).to_le_bytes());
        for phrase in &bank.phrases {
            out.push(match phrase.kind {
                SoundKind::Speech => 0,
                SoundKind::Effect => 1,
            });
            for value in [&phrase.filename, &phrase.name, &phrase.description] {
                field(&mut out, value.as_bytes())?;
            }
            field(
                &mut out,
                bank.original_sound(phrase.kind, &phrase.filename)
                    .ok_or("Original sound mapping is missing.")?
                    .as_str()
                    .as_bytes(),
            )?;
            match bank
                .sound(phrase.kind, &phrase.filename)
                .ok_or("A phrase has no sound state.")?
            {
                Sound::Missing => out.push(0),
                Sound::Original(path) => {
                    out.push(1);
                    field(&mut out, path.as_str().as_bytes())?;
                }
                Sound::User(bytes) => {
                    out.push(2);
                    field(&mut out, bytes)?;
                }
            }
        }
    }
    let hash = checksum(&out);
    out.extend_from_slice(&hash.to_le_bytes());
    // Same checked decoder covers structural/domain invariants before storage.
    decode(&out)?;
    Ok(out)
}
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Result<&'a [u8], String> {
        if count > self.0.len() {
            return Err("Saved sound banks are truncated.".to_owned());
        }
        let (value, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(value)
    }
    fn word(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    fn id(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }
    fn field(&mut self, max: usize) -> Result<&'a [u8], String> {
        let count = u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()) as usize;
        if count > max {
            return Err("A saved bank field exceeds its limit.".to_owned());
        }
        self.bytes(count)
    }
    fn text(&mut self, max: usize) -> Result<String, String> {
        String::from_utf8(self.field(max)?.to_vec())
            .map_err(|_| "Saved bank text is not UTF-8.".to_owned())
    }
}
pub(super) fn decode(bytes: &[u8]) -> Result<BankLibrary, String> {
    if bytes.len() < 30 || bytes.len() > MAX_LIBRARY_BYTES {
        return Err("Saved sound banks exceed their bounds or are truncated.".to_owned());
    }
    let (payload, tail) = bytes.split_at(bytes.len() - 8);
    if checksum(payload) != u64::from_le_bytes(tail.try_into().unwrap()) {
        return Err("Saved sound bank checksum failed; previous library retained.".to_owned());
    }
    let mut r = Reader(payload);
    if r.bytes(8)? != MAGIC || r.bytes(4)? != 1u32.to_le_bytes() {
        return Err("Unknown sound bank file/version; previous library retained.".to_owned());
    }
    let next_id = r.id()?;
    let count = usize::from(r.word()?);
    if count > MAX_BANKS || next_id == 0 {
        return Err("Invalid saved bank identities/count.".to_owned());
    }
    let mut library = BankLibrary {
        next_id,
        banks: Vec::with_capacity(count),
    };
    let mut total = 0usize;
    for _ in 0..count {
        let id = r.id()?;
        //Up to32 original bytes, each represented by at most3 UTF8 bytes.
        //The existing shared validator enforces the encoded field bound.
        let name = r.text(96)?;
        library.name_available(&name, None)?;
        if id == 0 || id >= next_id || library.banks.iter().any(|b| b.id == id) {
            return Err("Duplicate or invalid bank identity.".to_owned());
        }
        let catalogue = r.field(crate::bank_catalogue::MAX_BANK_CATALOGUE_BYTES)?;
        let catalogue_model = BankCatalogue::from_bytes(catalogue).string_err()?;
        let expected_speech: std::collections::BTreeSet<_> = catalogue_model
            .cues()
            .iter()
            .map(|p| p.wav_filename.as_str().to_ascii_lowercase())
            .collect();
        let count = usize::from(r.word()?);
        if count > MAX_PHRASES {
            return Err("Saved bank has too many phrases.".to_owned());
        }
        let mut bank = UserBank {
            id,
            name,
            phrases: Vec::with_capacity(count),
            sounds: BTreeMap::new(),
            originals: BTreeMap::new(),
            catalogue_bytes: Arc::from(catalogue),
        };
        for _ in 0..count {
            let kind = match r.bytes(1)?[0] {
                0 => SoundKind::Speech,
                1 => SoundKind::Effect,
                _ => return Err("Unknown bank sound category.".to_owned()),
            };
            let filename = r.text(255)?;
            validate_filename(&filename)?;
            let name = r.text(255)?;
            text(&name, 255)?;
            let description = r.text(4096)?;
            text(&description, 4096)?;
            let key = (kind, filename.to_ascii_lowercase());
            if bank.sounds.contains_key(&key) {
                return Err("Duplicate saved phrase filename/category.".to_owned());
            }
            let original = checked_original(&r.text(1024)?, kind, &filename)?;
            bank.originals.insert(key.clone(), original);
            let sound = match r.bytes(1)?[0] {
                0 => Sound::Missing,
                1 => {
                    let path = checked_original(&r.text(1024)?, kind, &filename)?;
                    Sound::Original(path)
                }
                2 => {
                    let data = r.field(MAX_SOUND_BYTES)?;
                    validate_pcm_wav(data)?;
                    total = total
                        .checked_add(data.len())
                        .ok_or("Bank sound size overflow.")?;
                    if total > MAX_LIBRARY_BYTES {
                        return Err("Saved user audio exceeds 32 MiB.".to_owned());
                    }
                    Sound::User(Arc::from(data))
                }
                _ => return Err("Unknown saved sound state.".to_owned()),
            };
            bank.sounds.insert(key, sound);
            bank.phrases.push(Phrase {
                name,
                filename,
                description,
                kind,
            });
        }
        let actual_speech: std::collections::BTreeSet<_> = bank
            .phrases
            .iter()
            .filter(|p| p.kind == SoundKind::Speech)
            .map(|p| p.filename.to_ascii_lowercase())
            .collect();
        if actual_speech != expected_speech {
            return Err("Saved speech mappings differ from their retained names.wdb catalogue; previous banks retained.".to_owned());
        }
        library.banks.push(bank);
    }
    if !r.0.is_empty() {
        return Err("Saved sound banks have trailing data.".to_owned());
    }
    Ok(library)
}
fn checked_original(value: &str, kind: SoundKind, filename: &str) -> Result<AssetPath, String> {
    let path = AssetPath::parse(value).string_err()?;
    let key = path.case_key();
    let prefix = format!("data/wav/{}/", kind.directory().to_ascii_lowercase());
    if !key.starts_with(&prefix) || !key.ends_with(&format!("/{}", filename.to_ascii_lowercase())) {
        return Err("A saved bank source is outside its speech/effect namespace.".to_owned());
    }
    let parts: Vec<_> = path.as_str()[prefix.len()..].split('/').collect();
    if (kind == SoundKind::Effect && parts.len() != 1) || parts.len() > 2 {
        return Err("Saved bank source is nested outside a bank.".to_owned());
    }
    if parts.len() == 2 {
        validate_bank_name(parts[0])?;
    }
    Ok(path)
}
