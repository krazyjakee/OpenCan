//! Terrain-owned named content codec. ContentStore owns atomic IO and root
//! guards; this module owns bounded validation and the durable editor baseline.
use super::*;

pub const FILE_NAME: &str = "terrain-v1.w2terrain";
pub const MAX_SAVED_BYTES: usize = 8 * 1024 * 1024;
const MAGIC: &[u8; 8] = b"W2TERR\x1a\0";
const VERSION: u32 = 3;
/// Native header and the newest version this build writes; a stored record
/// with a newer version is kept rather than replaced (REL-05).
pub const NATIVE_HEADER: ([u8; 8], u32) = (*MAGIC, VERSION);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainSave {
    document: TerrainDocument,
}

impl TerrainSave {
    pub fn new(document: TerrainDocument) -> Result<Self, String> {
        if document.needs_render {
            return Err("Update the edited terrain before saving.".to_owned());
        }
        Ok(Self { document })
    }
    pub fn document(&self) -> &TerrainDocument {
        &self.document
    }
    pub fn into_document(self) -> TerrainDocument {
        self.document
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        self.document.settings.validate()?;
        let settings = &self.document.settings;
        let mut bytes = Vec::with_capacity(self.document.landscape.len() + MASK_BYTES + 1024);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&settings.shape_seed.to_le_bytes());
        bytes.extend_from_slice(&settings.decoration_seed.to_le_bytes());
        let kind = match settings.kind {
            TerrainKind::Open => 0,
            TerrainKind::Cavern => 1,
        };
        bytes.extend_from_slice(&[
            settings.object_amount,
            settings.roughness[0],
            settings.roughness[1],
            kind | (u8::from(settings.use_drawing) << 1),
        ]);
        bytes.extend_from_slice(&settings.border_scalar.to_le_bytes());
        for name in [&settings.theme, &settings.water] {
            bytes.extend_from_slice(&(name.len() as u16).to_le_bytes());
            bytes.extend_from_slice(name.as_bytes());
        }
        bytes.extend_from_slice(&(self.document.landscape.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&self.document.landscape);
        // Both seeded geometry and Grafitti input remain independent of the
        // decorated collision plane. A later brush edit must not reapply objects.
        bytes.extend_from_slice(&(self.document.drawing.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&self.document.drawing);
        if let Some(code) = self.document.code_provenance() {
            if !code.matches(settings) || code.entered().len() > MAX_CODE_TEXT_BYTES {
                return Err(
                    "Saved terrain source code and shape disagree. Previous terrain retained."
                        .to_owned(),
                );
            }
            if code.entered().is_empty() {
                let tag = match code.profile() {
                    TerrainCodeProfile::OriginalText => 5,
                    TerrainCodeProfile::Windows1252 => 6,
                    _ => return Err("Invalid blank terrain code profile.".to_owned()),
                };
                bytes.push(tag);
                bytes.extend_from_slice(&code.resolved().to_le_bytes());
                bytes.extend_from_slice(
                    &code
                        .roughness()
                        .ok_or("Blank terrain code has no roughness.")?,
                );
            } else {
                bytes.push(match code.profile() {
                    TerrainCodeProfile::Numeric => 1,
                    TerrainCodeProfile::Canonical => 2,
                    TerrainCodeProfile::OriginalText => 3,
                    TerrainCodeProfile::Windows1252 => 4,
                });
                bytes.extend_from_slice(&(code.entered().len() as u16).to_le_bytes());
                bytes.extend_from_slice(code.entered().as_bytes());
            }
        } else {
            bytes.push(0);
        }
        match self.document.generation_preference() {
            None => bytes.push(0),
            Some(preference) => bytes.extend_from_slice(&[1, preference]),
        }
        if bytes.len() + 32 > MAX_SAVED_BYTES {
            return Err("Saved terrain exceeds eight MiB.".to_owned());
        }
        let digest = Sha256::digest(&bytes);
        bytes.extend_from_slice(&digest);
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 8 + 4 + 16 + 4 + 4 + 4 + MASK_BYTES + 32 || bytes.len() > MAX_SAVED_BYTES {
            return Err("Saved terrain is truncated or exceeds eight MiB.".to_owned());
        }
        let (record, checksum) = bytes.split_at(bytes.len() - 32);
        if &Sha256::digest(record)[..] != checksum {
            return Err(
                "Saved terrain checksum does not match. Previous terrain retained.".to_owned(),
            );
        }
        let mut reader = SavedReader {
            bytes: record,
            position: 0,
        };
        if reader.take(8)? != MAGIC {
            return Err("Unsupported saved terrain version.".to_owned());
        }
        let version = reader.word()?;
        if !matches!(version, 1 | 2 | VERSION) {
            return Err("Unsupported saved terrain version.".to_owned());
        }
        let shape_seed = reader.word()?;
        let decoration_seed = reader.word()?;
        let flags = reader.take(4)?;
        let object_amount = flags[0];
        let roughness = [flags[1], flags[2]];
        if flags[3] > 3 {
            return Err("Unsupported terrain kind or drawing mode.".to_owned());
        }
        let kind = if flags[3] & 1 == 0 {
            TerrainKind::Open
        } else {
            TerrainKind::Cavern
        };
        let use_drawing = flags[3] & 2 != 0;
        let border_scalar = reader.word()?;
        let theme = reader.name()?;
        let water = reader.name()?;
        let settings = TerrainSettings {
            shape_seed,
            kind,
            decoration_seed,
            object_amount,
            roughness,
            border_scalar,
            theme,
            water,
            use_drawing,
        };
        settings.validate()?;
        let length = reader.word()? as usize;
        if length > MAX_LANDSCAPE_BYTES {
            return Err("Saved landscape exceeds six MiB.".to_owned());
        }
        let landscape: Arc<[u8]> = Arc::from(reader.take(length)?);
        let drawing_length = reader.word()? as usize;
        if drawing_length != MASK_BYTES {
            return Err("Saved terrain drawing dimensions do not match.".to_owned());
        }
        let drawing = reader.take(drawing_length)?;
        let code = if version >= 2 {
            match reader.take(1)?[0] {
                0 => None,
                tag @ (5 | 6) => {
                    let shape = reader.word()?;
                    let roughness = reader.take(2)?.try_into().unwrap();
                    Some(TerrainCodeProvenance::randomized(
                        if tag == 5 {
                            TerrainCodeProfile::OriginalText
                        } else {
                            TerrainCodeProfile::Windows1252
                        },
                        shape,
                        roughness,
                    )?)
                }
                tag @ 1..=4 => {
                    let count = u16::from_le_bytes(reader.take(2)?.try_into().unwrap()) as usize;
                    if count > MAX_CODE_TEXT_BYTES {
                        return Err(
                            "Saved terrain source code exceeds the metadata limit.".to_owned()
                        );
                    }
                    let text = core::str::from_utf8(reader.take(count)?)
                        .map_err(|_| "Saved terrain source code is not UTF-8.")?;
                    Some(match tag {
                        1 => TerrainCodeProvenance::parse(text)?,
                        2 => TerrainCodeProvenance::parse_canonical(text)?,
                        3 => TerrainCodeProvenance::parse_text(text)?,
                        _ => TerrainCodeProvenance::parse_windows1252(text)?,
                    })
                }
                _ => return Err("Unsupported saved terrain code provenance.".to_owned()),
            }
        } else {
            None
        };
        let preference = if version >= 3 {
            match reader.take(1)?[0] {
                0 => None,
                1 => Some(reader.take(1)?[0]),
                _ => return Err("Unsupported saved terrain generation preference.".to_owned()),
            }
        } else {
            None
        };
        if reader.position != record.len() {
            return Err("Saved terrain has unexpected trailing data.".to_owned());
        }
        let mut document = TerrainDocument::from_landscape(landscape, settings)?;
        document.drawing = Arc::from(drawing);
        document = document
            .with_code_provenance(code)?
            .with_generation_preference(preference);
        Ok(Self { document })
    }
}

struct SavedReader<'a> {
    bytes: &'a [u8],
    position: usize,
}
impl<'a> SavedReader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .position
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or("Saved terrain is truncated.")?;
        let bytes = &self.bytes[self.position..end];
        self.position = end;
        Ok(bytes)
    }
    fn word(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn name(&mut self) -> Result<String, String> {
        let count = u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize;
        if count == 0 || count > 255 {
            return Err("Saved terrain resource name is invalid.".to_owned());
        }
        String::from_utf8(self.take(count)?.to_vec())
            .map_err(|_| "Saved terrain resource name is not UTF-8.".to_owned())
    }
}
