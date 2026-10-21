//! Checked terrain-code conversion. The decimal branch preserves the accepted
//! numeric editor contract. The original text setter consumes signed bytes;
//! conversion from a Unicode edit control must not guess an original code page.
use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainCodeError {
    UnsupportedText,
    DecimalRange,
}

impl fmt::Display for TerrainCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnsupportedText => "Enter a decimal shape code (signed 32-bit or 0–4294967295). Other code formats are unsupported.",
            Self::DecimalRange => "Shape code is outside its 32-bit range.",
        })
    }
}
impl core::error::Error for TerrainCodeError {}

///The existing signed-i32/unsigned-u32 numeric compatibility path. Whitespace
///trimming is retained as an existing Rust input behavior, not asserted to be
///the original arbitrary-text normalization. This function consumes no RNG.
pub fn parse_numeric_terrain_code(text: &str) -> Result<u32, TerrainCodeError> {
    let text = text.trim();
    if text.is_empty()
        || text.len() > 11
        || !text
            .strip_prefix('-')
            .unwrap_or(text)
            .bytes()
            .all(|byte| byte.is_ascii_digit())
    {
        return Err(TerrainCodeError::UnsupportedText);
    }
    if text.starts_with('-') {
        text.parse::<i32>().map(|value| value as u32)
    } else {
        text.parse::<u32>()
    }
    .map_err(|_| TerrainCodeError::DecimalRange)
}

///Original44831e canonical code: raw shape word followed by the two roughness
///bytes. Kind and decoration are separate retained inputs, not encoded here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanonicalTerrainCode {
    pub shape_seed: u32,
    pub roughness: [u8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanonicalCodeError {
    Length,
    HexDigit,
}
impl fmt::Display for CanonicalCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => {
                "A canonical terrain code contains exactly twelve hexadecimal characters."
            }
            Self::HexDigit => "A canonical terrain code contains only hexadecimal characters.",
        })
    }
}
impl core::error::Error for CanonicalCodeError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCodeError {
    EmptyNeedsFrontendRandom,
    EmbeddedNul,
    LocaleDependentHex,
}
impl fmt::Display for TextCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyNeedsFrontendRandom => "An empty original code requires the frontend random stream. Enter a nonempty code; previous terrain retained.",
            Self::EmbeddedNul => "Terrain codes cannot contain a NUL byte. Previous terrain retained.",
            Self::LocaleDependentHex => "The original twelve-byte non-ASCII hexadecimal classification is unproved. Previous terrain retained.",
        })
    }
}
impl core::error::Error for TextCodeError {}

///447d13: canonical twelve-hex codes bypass the fallback. Otherwise rotate the
///shape left four, add each SIGNED input byte with wrapping32, set both roughness
///words to50, then clear bit0. Kind and decoration are never changed here.
///The caller supplies original bytes, not UTF-8 guessed to be an ANSI code page.
///Empty input requires three draws from the actual shared frontend stream;
///this deterministic entry point rejects it before touching any stream.
pub fn parse_text_terrain_code(bytes: &[u8]) -> Result<CanonicalTerrainCode, TextCodeError> {
    if bytes.contains(&0) {
        return Err(TextCodeError::EmbeddedNul);
    }
    if bytes.is_empty() {
        return Err(TextCodeError::EmptyNeedsFrontendRandom);
    }
    if bytes.len() == 12
        && !bytes.is_ascii()
        && bytes
            .iter()
            .all(|byte| !byte.is_ascii() || byte.is_ascii_hexdigit())
    {
        return Err(TextCodeError::LocaleDependentHex);
    }
    parse_c_locale_terrain_code(bytes)
}

/// Original startup single-byte classification: the retained 498040 table
/// marks no byte128..255 as hexadecimal. The portable Windows-1252 editor
/// explicitly selects this classification; other runtime locales remain outside
/// this entry point's contract. The signed-byte fallback and arithmetic are
/// identical to the locale-independent setter paths.
pub fn parse_c_locale_terrain_code(bytes: &[u8]) -> Result<CanonicalTerrainCode, TextCodeError> {
    if bytes.contains(&0) {
        return Err(TextCodeError::EmbeddedNul);
    }
    if bytes.is_empty() {
        return Err(TextCodeError::EmptyNeedsFrontendRandom);
    }
    if let Ok(code) = parse_canonical_terrain_code(bytes) {
        return Ok(code);
    }
    let shape_seed = bytes.iter().fold(0_u32, |shape, &byte| {
        shape
            .rotate_left(4)
            .wrapping_add((byte as i8 as i32) as u32)
    }) & !1;
    Ok(CanonicalTerrainCode {
        shape_seed,
        roughness: [50, 50],
    })
}

///The explicitly borrowed496b00 stream for the original empty-input branch.
///Nonempty text consumes no draws; errors preserve the stream as well.
pub fn parse_text_terrain_code_with_random(
    bytes: &[u8],
    random: &mut crate::FrontendRandom,
) -> Result<CanonicalTerrainCode, TextCodeError> {
    if !bytes.is_empty() {
        return parse_text_terrain_code(bytes);
    }
    let shape_seed = u32::from(random.next_u15()) & !1;
    let roughness = [
        (random.next_u15() % 100) as u8,
        (random.next_u15() % 100) as u8,
    ];
    Ok(CanonicalTerrainCode {
        shape_seed,
        roughness,
    })
}

///The recovered ASCII branch of44854b/498040; no Unicode/code-page conversion
///or locale-dependent digit expansion is inferred. The original text setter
///calls this canonical branch before its separately recovered signed-byte fold.
pub fn parse_canonical_terrain_code(
    bytes: &[u8],
) -> Result<CanonicalTerrainCode, CanonicalCodeError> {
    if bytes.len() != 12 {
        return Err(CanonicalCodeError::Length);
    }
    let mut digits = [0_u8; 12];
    for (digit, &byte) in digits.iter_mut().zip(bytes) {
        *digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'A'..=b'F' => byte - b'A' + 10,
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return Err(CanonicalCodeError::HexDigit),
        };
    }
    let shape_seed = digits[..8]
        .iter()
        .fold(0_u32, |word, &digit| (word << 4) + u32::from(digit));
    let rough = |start: usize| {
        let raw = (digits[start] << 4) + digits[start + 1];
        if raw > 100 { raw % 100 } else { raw }
    };
    Ok(CanonicalTerrainCode {
        shape_seed,
        roughness: [rough(8), rough(10)],
    })
}

///4481da writes eight shape nibbles then two nibbles for each roughness word.
///This display does not include the separately selected open/cavern kind.
pub fn format_canonical_terrain_code(code: CanonicalTerrainCode) -> [u8; 12] {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = [0; 12];
    for (index, byte) in out[..8].iter_mut().enumerate() {
        *byte = HEX[((code.shape_seed >> ((7 - index) * 4)) & 15) as usize];
    }
    for (index, rough) in code.roughness.into_iter().enumerate() {
        out[8 + index * 2] = HEX[usize::from(rough >> 4)];
        out[9 + index * 2] = HEX[usize::from(rough & 15)];
    }
    out
}

#[cfg(test)]
mod tests;
