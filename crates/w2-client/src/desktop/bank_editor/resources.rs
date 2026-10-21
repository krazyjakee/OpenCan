//! The user's own BankEditor.exe presentation resources: control
//! captions (0x404020) and hover hints (0x403f40, chooser 0x4014d0) from its
//! string table, and the dialog background bitmap 130 that both dialogs tile
//! (0x405a0b mode 0, erase handler 0x405a63). Read through the asset source
//! at run time; no original text or artwork is part of the port.
use crate::frontend_menu::{BitmapResources, DialogTemplate, dib, languages::LanguageCatalog};
use std::collections::BTreeMap;
use w2_assets::AssetSource;

pub(super) const EXECUTABLE: &str = "Data/Wav/BankEditor.exe";
const MAX_EXECUTABLE_BYTES: usize = 4 * 1024 * 1024;
const BACKGROUND: u16 = 130;
const RT_BITMAP: u32 = 2;
const RT_DIALOG: u32 = 5;
const NEUTRAL_DIALOG: u16 = 1024;
const DIALOGS: [u16; 5] = [100, 102, 131, 144, 30721];
const UK_ENGLISH: u16 = 2057;
const MAX_BITMAP_SIDE: u32 = 1024;

/// Main-dialog controls with original captions and hints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    Scheme,
    Samples,
    SchemeList,
    SampleList,
    SaveAs,
    Delete,
    Play,
    Stop,
    Set,
    Restore,
    Finish,
    CandidatePlay,
    CandidateStop,
}

impl Control {
    /// String-table caption id (0x404020); `None` keeps the client label.
    fn caption(self) -> Option<u16> {
        Some(match self {
            Self::Samples => 0x44c,
            Self::Play => 0x44e,
            Self::Set => 0x44f,
            Self::SaveAs => 0x450,
            Self::Delete => 0x451,
            Self::Finish => 0x452,
            Self::Scheme => 0x453,
            Self::Stop => 0x458,
            Self::Restore => 0x465,
            _ => return None,
        })
    }
    /// String-table hint id (main 0x403f40, chooser 0x4014d0).
    fn hint(self) -> Option<u16> {
        Some(match self {
            Self::Play => 0x3ef,
            Self::Set => 0x3f0,
            Self::SampleList => 0x3f1,
            Self::SchemeList => 0x3f2,
            Self::SaveAs => 0x3f3,
            Self::Delete => 0x3f4,
            Self::Finish => 0x3f5,
            Self::CandidatePlay => 0x3f7,
            Self::CandidateStop => 0x3f8,
            Self::Restore => 0x3f9,
            Self::Stop => 0x3fa,
            _ => return None,
        })
    }
}

/// The window title string (0x404020 sets it last).
const TITLE: u16 = 0x454;

pub(super) struct Background {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) rgba: Vec<u8>,
}

pub(super) struct BankEditorResources {
    /// Captions follow the selected original language; `None` keeps the
    /// client's own labels.
    captions: Option<LanguageCatalog>,
    templates: BTreeMap<u16, DialogTemplate>,
    hints: Option<LanguageCatalog>,
    pub(super) background: Option<Background>,
}

impl BankEditorResources {
    /// `language`: the selected original frontend language, or `None` when
    /// the client's own labels are in use.
    pub(super) fn load(source: &dyn AssetSource, language: Option<u16>) -> Result<Self, String> {
        let data = source
            .read(EXECUTABLE)
            .map_err(|error| format!("BankEditor resources are unavailable: {error}"))?;
        if data.bytes.len() > MAX_EXECUTABLE_BYTES {
            return Err("BankEditor.exe exceeds its resource bound.".into());
        }
        Self::from_pe(&data.bytes, language)
    }

    pub(super) fn from_pe(bytes: &[u8], language: Option<u16>) -> Result<Self, String> {
        let available = LanguageCatalog::languages_in_pe(bytes)?;
        let catalog = |id: u16| LanguageCatalog::from_pe(bytes, id).ok();
        let captions = language
            .filter(|id| available.contains(id))
            .and_then(catalog);
        // Hints are original behaviour in either label mode: the selected
        // language when present, otherwise the installation's UK English.
        let hints = language
            .filter(|id| available.contains(id))
            .or_else(|| available.contains(&UK_ENGLISH).then_some(UK_ENGLISH))
            .and_then(catalog);
        let resources = BitmapResources::parse(bytes)?;
        let background = resources
            .resource(RT_BITMAP, BACKGROUND, None)?
            .map(decode_dib)
            .transpose()?;
        let mut templates = BTreeMap::new();
        for id in DIALOGS {
            // BankEditor stores its own dialogs under neutral1024; the
            // standard file-host template30721 is US English1033. Geometry
            // does not select or replace the separate caption catalogue.
            let languages = [
                language,
                Some(NEUTRAL_DIALOG),
                (id == 30721).then_some(1033),
            ];
            for lang in languages.into_iter().flatten() {
                if let Some(data) = resources.resource(RT_DIALOG, id, Some(lang))? {
                    if data.len() > DialogTemplate::MAX_BYTES {
                        return Err("BankEditor dialog exceeds its resource bound.".into());
                    }
                    templates.insert(id, DialogTemplate::from_bytes(data)?);
                    break;
                }
            }
        }
        Ok(Self {
            captions,
            templates,
            hints,
            background,
        })
    }

    pub(super) fn template(&self, id: u16) -> Option<&DialogTemplate> {
        self.templates.get(&id)
    }

    /// The original caption without its mnemonic marker, or the client label.
    pub(super) fn caption<'a>(
        &'a self,
        control: Control,
        client: &'a str,
    ) -> std::borrow::Cow<'a, str> {
        self.captions
            .as_ref()
            .zip(control.caption())
            .and_then(|(catalog, id)| catalog.text(id))
            .map_or(std::borrow::Cow::Borrowed(client), |text| {
                std::borrow::Cow::Owned(plain(text))
            })
    }

    pub(super) fn title(&self) -> Option<String> {
        self.captions.as_ref()?.text(TITLE).map(plain)
    }

    pub(super) fn hint(&self, control: Control) -> Option<&str> {
        self.hints.as_ref()?.text(control.hint()?)
    }
}

/// `&Play` → `Play`; `&&` keeps one literal ampersand.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, String> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| "Truncated BankEditor resource data.".to_owned())
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "Truncated BankEditor resource data.".to_owned())
}

/// A bottom-up or top-down indexed (4- or 8-bit, uncompressed) DIB.
pub(super) fn decode_dib(bitmap: &[u8]) -> Result<Background, String> {
    let header = u32_at(bitmap, 0)? as usize;
    let width = u32_at(bitmap, 4)?;
    let raw_height = u32_at(bitmap, 8)? as i32;
    let bits = u16_at(bitmap, 14)?;
    if header != 40
        || u16_at(bitmap, 12)? != 1
        || u32_at(bitmap, 16)? != 0
        || !matches!(bits, 4 | 8)
    {
        return Err("BankEditor background is not an uncompressed indexed bitmap.".into());
    }
    let height = raw_height.unsigned_abs();
    if width == 0 || height == 0 || width > MAX_BITMAP_SIDE || height > MAX_BITMAP_SIDE {
        return Err("BankEditor background has an unsupported size.".into());
    }
    let colours = match u32_at(bitmap, 32)? {
        0 => 1usize << bits,
        count if count as usize <= 1 << bits => count as usize,
        _ => return Err("BankEditor background palette is too large.".into()),
    };
    let palette = bitmap
        .get(header..header + colours * 4)
        .ok_or("Truncated BankEditor background palette.")?;
    let (width, height) = (width as usize, height as usize);
    let rows = bitmap
        .get(header + palette.len()..)
        .and_then(|rows| rows.get(..dib::stride(width, usize::from(bits)) * height))
        .ok_or("Truncated BankEditor background pixels.")?;
    let rgba = dib::indexed_rgba(
        palette,
        rows,
        (width, height),
        usize::from(bits),
        raw_height < 0,
        None,
    )
    .ok_or("BankEditor background pixel lies outside its palette.")?;
    Ok(Background {
        width,
        height,
        rgba,
    })
}
