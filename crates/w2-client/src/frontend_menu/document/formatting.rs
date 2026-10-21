//! Retained source metadata; these values do not select installed fonts or
//! manufacture native glyph metrics. Twips are 1/1440 inch, not device pixels.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontFamily {
    #[default]
    Unspecified,
    Roman,
    Swiss,
    Modern,
    Script,
    Decorative,
    Technical,
    Bidirectional,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontRecord {
    pub index: u16,
    pub name: String,
    pub family: FontFamily,
    /// Original RTF charset identifier, including Symbol (2). It is metadata,
    /// not an instruction to reinterpret the already decoded document text.
    pub charset: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParagraphFormat {
    pub before_twips: i32,
    pub after_twips: i32,
    pub left_twips: i32,
    pub right_twips: i32,
    /// Relative to the left indent; a negative value is a hanging indent.
    pub first_twips: i32,
    /// Explicit left-aligned tab stops relative to the text area's left margin,
    /// in sorted order. Repeated definitions of the same stop do not duplicate it.
    pub tabs: Vec<i32>,
    /// Source list reference only. Automatic numbering/list-table evaluation
    /// is outside this bounded profile; an existing pntext prefix is retained.
    pub list_id: Option<u16>,
    pub list_level: u8,
}
