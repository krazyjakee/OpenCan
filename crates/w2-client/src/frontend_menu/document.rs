//! Supplied frontend document data. This is a bounded text reader, not an RTF
//! host: embedded objects, fields, links and executable actions never run.
use std::io::Read;
use w2_assets::NativeDirectory;

pub const ABOUT_PATH: &str = "Data/About.rtf";
pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024;
const MAX_DEPTH: usize = 64;
const MAX_FONTS: usize = 256;
const MAX_FONT_NAME_BYTES: usize = 256;
const MAX_TABS: usize = 32;

mod formatting;
use crate::StringErr;
pub use formatting::{FontFamily, FontRecord, ParagraphFormat};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStyle {
    pub font: u16,
    pub half_points: u16,
    pub color: [u8; 3],
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        default_style()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: TextStyle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    pub text: String,
    pub runs: Vec<Run>,
    pub alignment: Alignment,
    /// Resolved style at the source paragraph/line terminator, or final source
    /// insertion point. Empty paragraphs inherit the preceding terminator.
    pub terminal_style: TextStyle,
    pub format: ParagraphFormat,
    /// UTF-8 bytes already present at the start of text/runs from pntext.
    /// The viewport must not insert a second bullet or tab for this prefix.
    pub list_prefix_bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub fonts: Vec<FontRecord>,
    pub default_font: u16,
    pub default_tab_twips: i32,
    pub text: String,
    pub paragraphs: Vec<Paragraph>,
}

/// Reuse the indexed, fingerprint-checked source and the existing cancellable
/// source worker. The smaller stream bound applies before allocating/reading.
pub(crate) fn load(
    source: &NativeDirectory,
    checkpoint: impl Fn() -> Result<(), String>,
) -> Result<Document, String> {
    checkpoint()?;
    let mut stream = source
        .open_stream(ABOUT_PATH, MAX_DOCUMENT_BYTES as u64)
        .map_err(|error| format!("Supplied About document is unavailable: {error}"))?;
    let expected = stream.info().bytes as usize;
    let mut bytes = Vec::with_capacity(expected);
    let mut chunk = [0; 2048];
    loop {
        checkpoint()?;
        let count = stream.read(&mut chunk).string_err()?;
        if count == 0 {
            break;
        }
        if bytes.len() + count > MAX_DOCUMENT_BYTES {
            return Err("About document exceeds its read bound.".to_owned());
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
    if bytes.len() != expected {
        return Err("About document changed while reading.".to_owned());
    }
    let document = Document::from_rtf(&bytes, &checkpoint)?;
    checkpoint()?;
    Ok(document)
}

#[derive(Clone)]
struct Group {
    skip: bool,
    hidden: bool,
    fallback: usize,
    colors: bool,
    color: usize,
    style: TextStyle,
    alignment: Alignment,
    format: ParagraphFormat,
    list_prefix: bool,
    font_table: bool,
    font_index: Option<u16>,
    font_family: FontFamily,
    font_charset: u8,
}

fn default_style() -> TextStyle {
    TextStyle {
        font: 0,
        half_points: 24,
        color: [0; 3],
        bold: false,
        italic: false,
        underline: false,
    }
}

fn resolved_style(group: &Group, palette: &[Option<[u8; 3]>]) -> Result<TextStyle, String> {
    let mut style = group.style;
    style.color = match palette.get(group.color) {
        Some(ink) => ink.unwrap_or([0; 3]),
        None if group.color == 0 => [0; 3],
        None => return Err("About document refers to an unavailable text colour.".to_owned()),
    };
    Ok(style)
}

fn append(
    text: &mut String,
    paragraphs: &mut Vec<Paragraph>,
    character: char,
    group: &Group,
    palette: &[Option<[u8; 3]>],
) -> Result<(), String> {
    if text
        .len()
        .checked_add(character.len_utf8())
        .is_none_or(|length| length > MAX_DOCUMENT_BYTES)
    {
        return Err("Decoded About text exceeds its bound.".to_owned());
    }
    let style = resolved_style(group, palette)?;
    text.push(character);
    paragraphs
        .last_mut()
        .expect("initial paragraph")
        .terminal_style = style;
    if character == '\n' {
        let paragraph = paragraphs.last_mut().expect("initial paragraph");
        paragraph.alignment = group.alignment;
        paragraph.format = group.format.clone();
        if paragraphs.len() >= 2048 {
            return Err("About document has too many paragraphs.".to_owned());
        }
        paragraphs.push(Paragraph {
            alignment: group.alignment,
            terminal_style: style,
            format: group.format.clone(),
            ..Paragraph::default()
        });
    } else {
        let paragraph = paragraphs.last_mut().expect("initial paragraph");
        paragraph.alignment = group.alignment;
        paragraph.format = group.format.clone();
        if group.list_prefix {
            if paragraph.list_prefix_bytes != paragraph.text.len() {
                return Err("About list prefix must precede paragraph text.".to_owned());
            }
            paragraph.list_prefix_bytes += character.len_utf8();
        }
        paragraph.text.push(character);
        if let Some(run) = paragraph.runs.last_mut().filter(|run| run.style == style) {
            run.text.push(character);
        } else {
            paragraph.runs.push(Run {
                text: character.to_string(),
                style,
            });
        }
    }
    Ok(())
}

impl Document {
    /// ANSI/Windows-1252 RTF1 text profile used by the supplied About file.
    /// Retains checked font references, explicit paragraph geometry and visible
    /// list prefixes alongside text size/colour/emphasis. Does not substitute
    /// fonts, evaluate list tables or provide native metrics. Active objects,
    /// fields and links remain omitted; unsupported layout domains fail closed.
    pub fn from_rtf(
        bytes: &[u8],
        checkpoint: impl Fn() -> Result<(), String>,
    ) -> Result<Self, String> {
        if bytes.len() > MAX_DOCUMENT_BYTES || !bytes.starts_with(b"{\\rtf1") {
            return Err(
                "Unsupported or oversized About document; expected ANSI RTF1 text.".to_owned(),
            );
        }
        let mut group = Group {
            skip: false,
            hidden: false,
            fallback: 1,
            colors: false,
            color: 0,
            style: default_style(),
            alignment: Alignment::Left,
            format: ParagraphFormat::default(),
            list_prefix: false,
            font_table: false,
            font_index: None,
            font_family: FontFamily::Unspecified,
            font_charset: 0,
        };
        let mut fonts = Vec::new();
        let mut font_name = String::new();
        let mut default_font = 0;
        let mut default_tab_twips = 720;
        let mut stack = Vec::new();
        let mut text = String::new();
        let mut paragraphs = vec![Paragraph::default()];
        let mut palette = Vec::new();
        let mut ink = [0; 3];
        let mut ink_set = false;
        let mut cursor = 0;
        let mut fallback = 0;
        let mut high_surrogate = None;
        let mut closed = false;
        let mut ansi = false;
        while cursor < bytes.len() {
            checkpoint()?;
            let byte = bytes[cursor];
            cursor += 1;
            if closed {
                if !byte.is_ascii_whitespace() {
                    return Err("Trailing About document data.".to_owned());
                }
                continue;
            }
            let mut character = None;
            match byte {
                b'{' => {
                    // A group delimiter terminates Unicode fallback scanning;
                    // fallback bytes cannot consume text from the next group.
                    fallback = 0;
                    if stack.len() == MAX_DEPTH {
                        return Err("About document nesting exceeds its bound.".to_owned());
                    }
                    stack.push(group.clone());
                }
                b'}' => {
                    fallback = 0;
                    // Resolve before restoring the synthetic pre-document group.
                    // That root restore must not turn a final empty row into fs24.
                    if stack.len() == 1 && !group.skip && !group.font_table {
                        let paragraph = paragraphs.last_mut().expect("initial paragraph");
                        paragraph.terminal_style = resolved_style(&group, &palette)?;
                        if paragraph.text.is_empty() {
                            paragraph.alignment = group.alignment;
                            paragraph.format = group.format.clone();
                        }
                    }
                    group = stack.pop().ok_or("Unbalanced About document groups.")?;
                    closed = stack.is_empty();
                }
                b'\\' => {
                    let symbol = *bytes
                        .get(cursor)
                        .ok_or("Truncated About document escape.")?;
                    cursor += 1;
                    match symbol {
                        b'\\' | b'{' | b'}' => character = Some(char::from(symbol)),
                        b'\'' => {
                            let pair = bytes
                                .get(cursor..cursor + 2)
                                .ok_or("Truncated About document character.")?;
                            let hex = |b: u8| {
                                char::from(b)
                                    .to_digit(16)
                                    .ok_or("Invalid About document hex character.")
                            };
                            character = Some(cp1252((hex(pair[0])? * 16 + hex(pair[1])?) as u8)?);
                            cursor += 2;
                        }
                        b'*' => group.skip = true,
                        b'~' => character = Some('\u{a0}'),
                        b'_' => character = Some('\u{2011}'),
                        b'-' | b'\r' | b'\n' => {}
                        symbol if symbol.is_ascii_alphabetic() => {
                            let start = cursor - 1;
                            while bytes.get(cursor).is_some_and(u8::is_ascii_alphabetic) {
                                cursor += 1;
                            }
                            if cursor - start > 32 {
                                return Err(
                                    "About document control word exceeds its bound.".to_owned()
                                );
                            }
                            let word = &bytes[start..cursor];
                            let negative = bytes.get(cursor) == Some(&b'-');
                            if negative {
                                cursor += 1;
                            }
                            let number_start = cursor;
                            let mut number = 0_i32;
                            while let Some(digit) = bytes.get(cursor).filter(|b| b.is_ascii_digit())
                            {
                                number = number
                                    .checked_mul(10)
                                    .and_then(|n| n.checked_add(i32::from(*digit - b'0')))
                                    .ok_or("About document number overflows.")?;
                                cursor += 1;
                            }
                            let number = (cursor > number_start).then_some(if negative {
                                -number
                            } else {
                                number
                            });
                            if negative && number.is_none() {
                                return Err("Invalid About document control number.".to_owned());
                            }
                            if bytes.get(cursor) == Some(&b' ') {
                                cursor += 1;
                            }
                            match word {
                                b"rtf" if number != Some(1) => {
                                    return Err(
                                        "Unsupported About document RTF version.".to_owned()
                                    );
                                }
                                b"ansi" => ansi = true,
                                b"ansicpg" if number != Some(1252) => {
                                    return Err("Unsupported About document code page.".to_owned());
                                }
                                b"mac" | b"pc" | b"pca" | b"upr" | b"bin" => {
                                    return Err(
                                        "Unsupported About document encoding or binary data."
                                            .to_owned(),
                                    );
                                }
                                b"colortbl" => {
                                    group.skip = true;
                                    group.colors = true;
                                }
                                b"red" | b"green" | b"blue" if group.colors => {
                                    let component = match word {
                                        b"red" => 0,
                                        b"green" => 1,
                                        _ => 2,
                                    };
                                    ink[component] = u8::try_from(
                                        number.ok_or("Missing About colour component.")?,
                                    )
                                    .map_err(|_| "Invalid About colour component.")?;
                                    ink_set = true;
                                }
                                b"fonttbl" if !group.skip => group.font_table = true,
                                b"f" if group.font_table && !group.skip => {
                                    if !font_name.trim().is_empty() {
                                        return Err("Unterminated About font name.".to_owned());
                                    }
                                    font_name.clear();
                                    group.font_index = Some(
                                        u16::try_from(number.ok_or("Missing About font index.")?)
                                            .map_err(|_| "Invalid About font index.")?,
                                    );
                                    group.font_family = FontFamily::Unspecified;
                                    group.font_charset = 0;
                                }
                                b"fcharset" if group.font_table && !group.skip => {
                                    group.font_charset =
                                        u8::try_from(number.ok_or("Missing About font charset.")?)
                                            .map_err(|_| "Invalid About font charset.")?;
                                }
                                b"fnil" | b"froman" | b"fswiss" | b"fmodern" | b"fscript"
                                | b"fdecor" | b"ftech" | b"fbidi"
                                    if group.font_table && !group.skip =>
                                {
                                    group.font_family = match word {
                                        b"froman" => FontFamily::Roman,
                                        b"fswiss" => FontFamily::Swiss,
                                        b"fmodern" => FontFamily::Modern,
                                        b"fscript" => FontFamily::Script,
                                        b"fdecor" => FontFamily::Decorative,
                                        b"ftech" => FontFamily::Technical,
                                        b"fbidi" => FontFamily::Bidirectional,
                                        _ => FontFamily::Unspecified,
                                    };
                                }
                                b"stylesheet" | b"info" | b"listtable" | b"listoverridetable"
                                | b"pict" | b"object" | b"field" | b"header" | b"footer"
                                | b"footnote" => group.skip = true,
                                b"deff" if !group.skip && !group.font_table => {
                                    default_font =
                                        u16::try_from(number.ok_or("Missing About default font.")?)
                                            .map_err(|_| "Invalid About default font.")?;
                                    group.style.font = default_font;
                                }
                                b"deftab" if !group.skip && !group.font_table => {
                                    default_tab_twips = number
                                        .filter(|n| *n > 0)
                                        .ok_or("Invalid About default tab interval.")?;
                                }
                                b"f" if !group.skip => {
                                    group.style.font =
                                        u16::try_from(number.ok_or("Missing About text font.")?)
                                            .map_err(|_| "Invalid About text font.")?;
                                }
                                b"v" => group.hidden = number != Some(0),
                                b"plain" => {
                                    group.hidden = false;
                                    group.style = default_style();
                                    group.style.font = default_font;
                                    group.color = 0;
                                }
                                b"pard" => {
                                    group.alignment = Alignment::Left;
                                    group.format = ParagraphFormat::default();
                                }
                                b"sb" | b"sa" | b"li" | b"ri" | b"fi"
                                    if !group.skip && !group.font_table =>
                                {
                                    let value =
                                        number.ok_or("Missing About paragraph dimension.")?;
                                    match word {
                                        b"sb" => group.format.before_twips = value,
                                        b"sa" => group.format.after_twips = value,
                                        b"li" => group.format.left_twips = value,
                                        b"ri" => group.format.right_twips = value,
                                        _ => group.format.first_twips = value,
                                    }
                                }
                                b"tx" if !group.skip && !group.font_table => {
                                    let value = number
                                        .filter(|n| *n >= 0)
                                        .ok_or("Invalid About tab stop.")?;
                                    if let Err(position) = group.format.tabs.binary_search(&value) {
                                        if group.format.tabs.len() == MAX_TABS {
                                            return Err(
                                                "About tab stops exceed their bound.".to_owned()
                                            );
                                        }
                                        group.format.tabs.insert(position, value);
                                    }
                                }
                                b"ls" if !group.skip && !group.font_table => {
                                    let value = u16::try_from(
                                        number.ok_or("Missing About list reference.")?,
                                    )
                                    .map_err(|_| "Invalid About list reference.")?;
                                    group.format.list_id = (value != 0).then_some(value);
                                }
                                b"ilvl" if !group.skip && !group.font_table => {
                                    group.format.list_level = match number {
                                        Some(n @ 0..=8) => n as u8,
                                        _ => return Err("Unsupported About list level.".to_owned()),
                                    };
                                }
                                b"pntext" if !group.skip => group.list_prefix = true,
                                b"tqr" | b"tqc" | b"tqdec" | b"qj" | b"rtlpar" | b"intbl"
                                | b"trowd" | b"cell" | b"row" | b"page" | b"sl" | b"slmult"
                                | b"tldot" | b"tlhyph" | b"tlul" | b"tlth" | b"tleq"
                                    if !group.skip && !group.font_table =>
                                {
                                    return Err("Unsupported About paragraph layout.".to_owned());
                                }
                                b"qc" => group.alignment = Alignment::Center,
                                b"qr" => group.alignment = Alignment::Right,
                                b"ql" => group.alignment = Alignment::Left,
                                b"b" => group.style.bold = number != Some(0),
                                b"i" => group.style.italic = number != Some(0),
                                b"ul" => group.style.underline = number != Some(0),
                                b"ulnone" => group.style.underline = false,
                                b"fs" if !group.skip => {
                                    group.style.half_points = match number {
                                        Some(n @ 1..=384) => n as u16,
                                        _ => return Err("Unsupported About text size.".to_owned()),
                                    }
                                }
                                b"cf" if !group.skip => {
                                    group.color = match number {
                                        Some(n @ 0..=255) => n as usize,
                                        _ => {
                                            return Err(
                                                "Invalid About text colour index.".to_owned()
                                            );
                                        }
                                    }
                                }
                                b"uc" => {
                                    group.fallback =
                                        match number {
                                            Some(n @ 0..=16) => n as usize,
                                            _ => return Err(
                                                "Invalid About document Unicode fallback count."
                                                    .to_owned(),
                                            ),
                                        }
                                }
                                b"u" if group.font_table && !group.skip => {
                                    return Err("Unsupported Unicode About font name.".to_owned());
                                }
                                b"u" if !group.skip && !group.hidden => {
                                    let value = number
                                        .filter(|n| (-32768..=65535).contains(n))
                                        .ok_or("Invalid About document Unicode character.")?
                                        as u16;
                                    if let Some(high) = high_surrogate.take() {
                                        if !(0xdc00..=0xdfff).contains(&value) {
                                            return Err(
                                                "Unpaired About document Unicode surrogate."
                                                    .to_owned(),
                                            );
                                        }
                                        let scalar = 0x10000
                                            + ((u32::from(high) - 0xd800) << 10)
                                            + u32::from(value)
                                            - 0xdc00;
                                        append(
                                            &mut text,
                                            &mut paragraphs,
                                            char::from_u32(scalar)
                                                .ok_or("Invalid About document Unicode scalar.")?,
                                            &group,
                                            &palette,
                                        )?;
                                    } else if (0xd800..=0xdbff).contains(&value) {
                                        high_surrogate = Some(value);
                                    } else {
                                        append(
                                            &mut text,
                                            &mut paragraphs,
                                            char::from_u32(u32::from(value)).ok_or(
                                                "Unpaired About document Unicode surrogate.",
                                            )?,
                                            &group,
                                            &palette,
                                        )?;
                                    }
                                    fallback = group.fallback;
                                }
                                b"par" | b"line" => character = Some('\n'),
                                b"tab" => character = Some('\t'),
                                b"lquote" => character = Some('\u{2018}'),
                                b"rquote" => character = Some('\u{2019}'),
                                b"ldblquote" => character = Some('\u{201c}'),
                                b"rdblquote" => character = Some('\u{201d}'),
                                b"endash" => character = Some('\u{2013}'),
                                b"emdash" => character = Some('\u{2014}'),
                                b"bullet" => character = Some('\u{2022}'),
                                _ => {} // No active semantics for unknown controls.
                            }
                            if !group.skip
                                && !group.font_table
                                && matches!(
                                    word,
                                    b"pard"
                                        | b"qc"
                                        | b"qr"
                                        | b"ql"
                                        | b"sb"
                                        | b"sa"
                                        | b"li"
                                        | b"ri"
                                        | b"fi"
                                        | b"tx"
                                        | b"ls"
                                        | b"ilvl"
                                )
                            {
                                let paragraph = paragraphs.last_mut().expect("initial paragraph");
                                paragraph.alignment = group.alignment;
                                paragraph.format = group.format.clone();
                            }
                        }
                        _ => return Err("Invalid About document escape.".to_owned()),
                    }
                }
                b'\r' | b'\n' => {} // RTF source wrapping is not a paragraph break.
                0..=31 if byte != b'\t' => {
                    return Err("Invalid About document control character.".to_owned());
                }
                b';' if group.font_table && !group.skip => {
                    let index = group.font_index.ok_or("About font name has no index.")?;
                    let name = font_name.trim();
                    if name.is_empty()
                        || fonts.len() == MAX_FONTS
                        || fonts.iter().any(|font: &FontRecord| font.index == index)
                    {
                        return Err("Invalid or excessive About font table.".to_owned());
                    }
                    fonts.push(FontRecord {
                        index,
                        name: name.to_owned(),
                        family: group.font_family,
                        charset: group.font_charset,
                    });
                    font_name.clear();
                    group.font_index = None;
                }
                b';' if group.colors => {
                    if palette.len() >= 256 {
                        return Err("About colour table exceeds its bound.".to_owned());
                    }
                    palette.push(ink_set.then_some(ink));
                    ink = [0; 3];
                    ink_set = false;
                }
                _ => character = Some(cp1252(byte)?),
            }
            if let Some(character) = character {
                if fallback > 0 {
                    fallback -= 1;
                } else if group.font_table && !group.skip {
                    if !character.is_whitespace() || group.font_index.is_some() {
                        if group.font_index.is_none()
                            || character.is_control()
                            || font_name.len() + character.len_utf8() > MAX_FONT_NAME_BYTES
                        {
                            return Err("Invalid or excessive About font name.".to_owned());
                        }
                        font_name.push(character);
                    }
                } else if !group.skip && !group.hidden {
                    if high_surrogate.is_some() {
                        return Err("Unpaired About document Unicode surrogate.".to_owned());
                    }
                    append(&mut text, &mut paragraphs, character, &group, &palette)?;
                }
            }
            if text.len() > MAX_DOCUMENT_BYTES {
                return Err("Decoded About text exceeds its bound.".to_owned());
            }
        }
        if !closed || !stack.is_empty() || high_surrogate.is_some() || fallback > 0 {
            return Err("Truncated About document.".to_owned());
        }
        if !ansi || text.trim().is_empty() {
            return Err("About document has no supported visible text.".to_owned());
        }
        if !font_name.trim().is_empty() {
            return Err("Unterminated About font name.".to_owned());
        }
        if !fonts.is_empty() {
            if !fonts.iter().any(|font| font.index == default_font)
                || paragraphs.iter().any(|paragraph| {
                    !fonts
                        .iter()
                        .any(|font| font.index == paragraph.terminal_style.font)
                        || paragraph
                            .runs
                            .iter()
                            .any(|run| !fonts.iter().any(|font| font.index == run.style.font))
                })
            {
                return Err("About document refers to an unavailable font.".to_owned());
            }
        } else if default_font != 0
            || paragraphs.iter().any(|paragraph| {
                paragraph.terminal_style.font != 0
                    || paragraph.runs.iter().any(|run| run.style.font != 0)
            })
        {
            return Err("About document refers to an unavailable font table.".to_owned());
        }
        Ok(Self {
            text,
            paragraphs,
            fonts,
            default_font,
            default_tab_twips,
        })
    }
}

fn cp1252(byte: u8) -> Result<char, String> {
    match byte {
        0 => None,
        _ => w2_formats::legacy_text::decode_windows1252_byte(byte),
    }
    .ok_or_else(|| "Undefined Windows-1252 About character.".to_owned())
}
