//! Text formats, layout jobs, shaping and the thread-local layout cache.
use super::*;

mod document;
pub use document::{DocumentLayoutError, ParagraphLayout};

#[derive(Clone, Debug, PartialEq)]
pub enum FontFamily {
    Proportional,
    Monospace,
    Name(Arc<str>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct FontId {
    pub size: f32,
    pub family: FontFamily,
}
impl FontId {
    pub fn proportional(size: f32) -> Self {
        Self {
            size,
            family: FontFamily::Proportional,
        }
    }
    pub fn monospace(size: f32) -> Self {
        Self {
            size,
            family: FontFamily::Monospace,
        }
    }
}
impl Default for FontId {
    fn default() -> Self {
        Self::proportional(14.0)
    }
}
#[derive(Clone, Debug)]
pub struct TextFormat {
    pub font_id: FontId,
    pub color: Color32,
    pub italics: bool,
    pub underline: Stroke,
    pub strikethrough: Stroke,
    pub background: Color32,
}
impl Default for TextFormat {
    fn default() -> Self {
        Self {
            font_id: FontId::default(),
            color: Color32::WHITE,
            italics: false,
            underline: Stroke::NONE,
            strikethrough: Stroke::NONE,
            background: Color32::TRANSPARENT,
        }
    }
}
#[derive(Clone, Debug)]
pub struct LayoutSection {
    pub leading_space: f32,
    pub byte_range: Range<usize>,
    pub format: TextFormat,
}
#[derive(Clone, Debug)]
pub struct TextWrapping {
    pub max_width: f32,
    pub max_rows: usize,
    pub break_anywhere: bool,
}
impl Default for TextWrapping {
    fn default() -> Self {
        Self {
            max_width: f32::INFINITY,
            max_rows: usize::MAX,
            break_anywhere: false,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct LayoutJob {
    pub text: String,
    pub sections: Vec<LayoutSection>,
    pub wrap: TextWrapping,
    pub halign: Align,
}
impl LayoutJob {
    pub fn append(&mut self, text: &str, leading_space: f32, format: TextFormat) {
        let start = self.text.len();
        self.text.push_str(text);
        self.sections.push(LayoutSection {
            leading_space,
            byte_range: start..self.text.len(),
            format,
        });
    }
}
#[derive(Clone, Debug)]
pub struct Galley {
    pub job: Arc<LayoutJob>,
    pub rect: Rect,
    pub(crate) glyphs: Vec<PlacedGlyph>,
    pub(crate) ink_rect: Rect,
    cursors: Vec<Pos2>,
    rows: Vec<TextRow>,
    line_height: f32,
    pub(crate) layout_identity: Option<Arc<[u8]>>,
}
#[derive(Clone, Debug)]
pub(crate) struct PlacedGlyph {
    pub character: char,
    pub char_index: usize,
    pub section: Option<usize>,
    pub pos: Pos2,
    pub top: f32,
    pub advance: f32,
    pub font_id: FontId,
    pub italic: bool,
    pub line_height: f32,
}
#[derive(Clone, Debug)]
struct TextRow {
    characters: Range<usize>,
    glyphs: Range<usize>,
    top: f32,
    height: f32,
    left: f32,
    width: f32,
    newline: bool,
    // Suffix minimum and prefix maximum of painted vertical bounds. These
    // remain monotone even when a large glyph overhangs neighbouring rows.
    paint_min_y: f32,
    paint_max_y: f32,
}
impl Galley {
    pub(crate) fn raster_glyphs(&self, min_y: f64, max_y: f64) -> &[PlacedGlyph] {
        let first = self
            .rows
            .partition_point(|row| f64::from(row.paint_max_y) < min_y);
        let end = self
            .rows
            .partition_point(|row| f64::from(row.paint_min_y) <= max_y);
        if first >= end {
            return &self.glyphs[..0];
        }
        &self.glyphs[self.rows[first].glyphs.start..self.rows[end - 1].glyphs.end]
    }

    fn prepare_paint_rows(&mut self) {
        self.ink_rect = Rect::NOTHING;
        if self
            .glyphs
            .iter()
            .any(|glyph| !glyph.pos.x.is_finite() || !glyph.pos.y.is_finite())
        {
            for row in &mut self.rows {
                row.paint_min_y = f32::NEG_INFINITY;
                row.paint_max_y = f32::INFINITY;
            }
            return;
        }
        for row in &mut self.rows {
            let glyphs = &self.glyphs[row.glyphs.clone()];
            let ink = text_ink_rect(glyphs);
            self.ink_rect = self.ink_rect.union(ink);
            row.paint_min_y = row.top.min(ink.min.y);
            row.paint_max_y = (row.top + row.height).max(ink.max.y);
            for glyph in glyphs {
                if let Some(format) = glyph.section.map(|index| &self.job.sections[index].format) {
                    for (stroke, y) in [
                        (format.underline, glyph.pos.y + 1.0),
                        (format.strikethrough, glyph.pos.y - glyph.font_id.size * 0.3),
                    ] {
                        if stroke.width > 0.0 && stroke.color.a() > 0 {
                            row.paint_min_y = row.paint_min_y.min(y);
                            row.paint_max_y = row.paint_max_y.max(y + stroke.width);
                        }
                    }
                }
            }
        }
        let mut bottom = f32::NEG_INFINITY;
        for row in &mut self.rows {
            bottom = bottom.max(row.paint_max_y);
            row.paint_max_y = bottom;
        }
        let mut top = f32::INFINITY;
        for row in self.rows.iter_mut().rev() {
            top = top.min(row.paint_min_y);
            row.paint_min_y = top;
        }
    }

    pub fn text(&self) -> &str {
        &self.job.text
    }
    pub fn size(&self) -> Vec2 {
        self.rect.size()
    }
    /// Cursor indices count Unicode scalar values, never UTF-8 bytes.
    /// A wrap boundary belongs to the beginning of its next row.
    pub fn cursor_position(&self, char_index: usize) -> Pos2 {
        self.cursors
            .get(char_index)
            .copied()
            .unwrap_or_else(|| self.cursors.last().copied().unwrap_or(Pos2::ZERO))
    }
    /// The visual caret follows the actual row height, including styled and
    /// empty document rows. Indices use the same Unicode-scalar cursor map.
    pub fn cursor_rect(&self, char_index: usize) -> Rect {
        let position = self.cursor_position(char_index);
        let height = self
            .rows
            .iter()
            .rev()
            .find(|row| row.top <= position.y)
            .or_else(|| self.rows.first())
            .map_or(self.line_height, |row| row.height);
        Rect::from_min_size(position, vec2(1.0, height))
    }
    pub fn cursor_from_pos(&self, pos: Pos2) -> usize {
        if self.rows.is_empty() {
            return 0;
        }
        let mut row_index = self
            .rows
            .partition_point(|row| row.top <= pos.y)
            .saturating_sub(1)
            .min(self.rows.len() - 1);
        let previous_bottom = self.rows[row_index].top + self.rows[row_index].height;
        if let Some(next) = self.rows.get(row_index + 1)
            && pos.y > previous_bottom
            && next.top - pos.y < pos.y - previous_bottom
        {
            row_index += 1;
        }
        let row = &self.rows[row_index];
        if row_index + 1 == self.rows.len() && row.newline && pos.y >= row.top + row.height {
            return row.characters.end + 1;
        }
        for glyph in &self.glyphs[row.glyphs.clone()] {
            if pos.x < glyph.pos.x + glyph.advance * 0.5 {
                return glyph.char_index;
            }
        }
        row.characters.end
    }
    pub fn line_height(&self) -> f32 {
        self.line_height
    }
    /// Selection spans use the same wrapped rows and advances as rasterization.
    pub fn selection_rects(&self, selected: Range<usize>) -> Vec<Rect> {
        if selected.start >= selected.end {
            return Vec::new();
        }
        let mut rectangles = Vec::new();
        for row in &self.rows {
            let start = selected.start.max(row.characters.start);
            let end = selected.end.min(row.characters.end);
            let newline = row.newline
                && selected.start <= row.characters.end
                && selected.end > row.characters.end;
            if start < end || newline {
                let left = if start >= row.characters.end {
                    row.left + row.width
                } else {
                    self.cursor_position(start).x
                };
                let mut right = if end >= row.characters.end {
                    row.left + row.width
                } else {
                    self.cursor_position(end).x
                };
                if newline {
                    right += (row.height * 0.25).max(1.0);
                }
                rectangles.push(Rect::from_min_max(
                    pos2(left, row.top),
                    pos2(right.max(left), row.top + row.height),
                ));
            }
        }
        rectangles
    }
}
#[derive(Clone, Debug, Default)]
pub struct Fonts;
impl Fonts {
    pub fn layout_no_wrap(&mut self, text: String, font_id: FontId, color: Color32) -> Arc<Galley> {
        let mut job = LayoutJob::default();
        job.append(
            &text,
            0.0,
            TextFormat {
                font_id,
                color,
                ..TextFormat::default()
            },
        );
        self.layout_job(job)
    }
    pub fn layout(
        &mut self,
        text: String,
        font_id: FontId,
        color: Color32,
        wrap_width: f32,
    ) -> Arc<Galley> {
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap_width;
        job.append(
            &text,
            0.0,
            TextFormat {
                font_id,
                color,
                ..TextFormat::default()
            },
        );
        self.layout_job(job)
    }
    pub fn layout_job(&mut self, job: LayoutJob) -> Arc<Galley> {
        let key = match CPU_LAYOUT_CACHE.with(|cache| {
            cache
                .borrow_mut()
                .probe(|bytes| write_layout_job_bytes(b"", &job, bytes))
        }) {
            ProbeResult::Hit(galley) => return galley,
            ProbeResult::Miss(key) => Some(key),
            ProbeResult::Uncacheable => None,
        };
        let mut galley = layout_text(job);
        galley.layout_identity = key.clone();
        let galley = Arc::new(galley);
        if let Some(key) = key {
            CPU_LAYOUT_CACHE.with(|cache| cache.borrow_mut().insert(key, galley.clone()));
        }
        galley
    }
}

// The byte budget is the effective bound; the entry cap only stops a screen
// of many tiny strings from growing the index without limit.
const LAYOUT_CACHE_ENTRIES: usize = 4096;
const LAYOUT_CACHE_BYTES: usize = 8 * 1024 * 1024;
const LAYOUT_CACHE_KEY_BYTES: usize = 1024 * 1024;

struct CachedLayout {
    galley: Arc<Galley>,
    bytes: usize,
    last_used: u64,
}
enum ProbeResult {
    Hit(Arc<Galley>),
    Miss(Arc<[u8]>),
    Uncacheable,
}

/// Least-recently-used layouts keyed by their exact identity bytes. The key
/// allocation is shared with the cached Galley's `layout_identity`.
struct LayoutCache {
    entries: HashMap<Arc<[u8]>, CachedLayout>,
    scratch: Vec<u8>,
    clock: u64,
    bytes: usize,
    entry_limit: usize,
    byte_limit: usize,
}
impl Default for LayoutCache {
    fn default() -> Self {
        Self::with_limits(LAYOUT_CACHE_ENTRIES, LAYOUT_CACHE_BYTES)
    }
}
impl LayoutCache {
    fn with_limits(entry_limit: usize, byte_limit: usize) -> Self {
        Self {
            entries: HashMap::new(),
            scratch: Vec::new(),
            clock: 0,
            bytes: 0,
            entry_limit,
            byte_limit,
        }
    }
    fn fixed_bytes(&self) -> usize {
        std::mem::size_of::<Self>().saturating_add(
            self.entries
                .capacity()
                .saturating_mul(std::mem::size_of::<(Arc<[u8]>, CachedLayout)>() + 1),
        )
    }
    #[cfg(test)]
    fn get(&mut self, key: &[u8]) -> Option<Arc<Galley>> {
        let entry = self.entries.get_mut(key)?;
        self.clock += 1;
        entry.last_used = self.clock;
        Some(entry.galley.clone())
    }
    fn probe(&mut self, write_key: impl FnOnce(&mut Vec<u8>) -> bool) -> ProbeResult {
        if !write_key(&mut self.scratch) {
            return ProbeResult::Uncacheable;
        }
        if let Some(entry) = self.entries.get_mut(self.scratch.as_slice()) {
            self.clock += 1;
            entry.last_used = self.clock;
            return ProbeResult::Hit(entry.galley.clone());
        }
        ProbeResult::Miss(Arc::<[u8]>::from(self.scratch.as_slice()))
    }
    fn insert(&mut self, key: Arc<[u8]>, galley: Arc<Galley>) {
        let bytes = layout_owned_bytes(&galley).saturating_add(key.len());
        let budget = self.byte_limit.saturating_sub(self.fixed_bytes());
        if self.entry_limit == 0 || bytes > budget {
            return;
        }
        while self.entries.len() >= self.entry_limit || self.bytes.saturating_add(bytes) > budget {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                return;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
        }
        self.clock += 1;
        let entry = CachedLayout {
            galley,
            bytes,
            last_used: self.clock,
        };
        if let Some(replaced) = self.entries.insert(key, entry) {
            self.bytes = self.bytes.saturating_sub(replaced.bytes);
        }
        self.bytes = self.bytes.saturating_add(bytes);
    }
}
thread_local! {
    // Fonts stays a lightweight unit API. The immutable font registry and full
    // job key make layouts reusable across native redraws on the same thread.
    static CPU_LAYOUT_CACHE: RefCell<LayoutCache> = RefCell::new(LayoutCache::default());
}

#[cfg(test)]
fn layout_cache_key(job: &LayoutJob) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    write_layout_job_bytes(b"", job, &mut bytes).then_some(bytes)
}

/// Exact, injective serialization of every layout-affecting job field after
/// `prefix`.
fn write_layout_job_bytes(prefix: &[u8], job: &LayoutJob, bytes: &mut Vec<u8>) -> bool {
    bytes.clear();
    let LayoutJob {
        text,
        sections,
        wrap,
        halign,
    } = job;
    if text.len() > 64 * 1024 || sections.len() > 4096 {
        return false;
    }
    let named_bytes = sections.iter().fold(0_usize, |total, section| {
        total.saturating_add(match &section.format.font_id.family {
            FontFamily::Name(name) => name.len(),
            _ => 0,
        })
    });
    let estimated = text
        .len()
        .saturating_add(sections.len().saturating_mul(96))
        .saturating_add(named_bytes)
        .saturating_add(64);
    if estimated > LAYOUT_CACHE_KEY_BYTES {
        return false;
    }
    bytes.reserve(prefix.len().saturating_add(estimated));
    bytes.extend_from_slice(prefix);
    fn integer(bytes: &mut Vec<u8>, value: usize) {
        bytes.extend_from_slice(&(value as u64).to_le_bytes());
    }
    fn string(bytes: &mut Vec<u8>, value: &str) {
        integer(bytes, value.len());
        bytes.extend_from_slice(value.as_bytes());
    }
    fn stroke(bytes: &mut Vec<u8>, stroke: &Stroke) {
        let Stroke { width, color } = stroke;
        bytes.extend_from_slice(&width.to_bits().to_le_bytes());
        bytes.extend_from_slice(&color.to_array());
    }
    string(bytes, text);
    let TextWrapping {
        max_width,
        max_rows,
        break_anywhere,
    } = wrap;
    bytes.extend_from_slice(&max_width.to_bits().to_le_bytes());
    integer(bytes, *max_rows);
    bytes.push(u8::from(*break_anywhere));
    bytes.push(match halign {
        Align::Min => 0,
        Align::Center => 1,
        Align::Max => 2,
    });
    integer(bytes, sections.len());
    for section in sections {
        let LayoutSection {
            leading_space,
            byte_range,
            format,
        } = section;
        bytes.extend_from_slice(&leading_space.to_bits().to_le_bytes());
        integer(bytes, byte_range.start);
        integer(bytes, byte_range.end);
        let TextFormat {
            font_id,
            color,
            italics,
            underline,
            strikethrough,
            background,
        } = format;
        let FontId { size, family } = font_id;
        bytes.extend_from_slice(&size.to_bits().to_le_bytes());
        match family {
            FontFamily::Proportional => bytes.push(0),
            FontFamily::Monospace => bytes.push(1),
            FontFamily::Name(name) => {
                bytes.push(2);
                string(bytes, name);
            }
        }
        bytes.extend_from_slice(&color.to_array());
        bytes.push(u8::from(*italics));
        stroke(bytes, underline);
        stroke(bytes, strikethrough);
        bytes.extend_from_slice(&background.to_array());
    }
    true
}

fn layout_owned_bytes(galley: &Galley) -> usize {
    let Galley {
        job,
        rect: _,
        glyphs,
        ink_rect: _,
        cursors,
        rows,
        line_height: _,
        layout_identity,
    } = galley;
    let mut bytes = std::mem::size_of::<Galley>()
        .saturating_add(std::mem::size_of::<LayoutJob>())
        .saturating_add(4 * std::mem::size_of::<usize>())
        .saturating_add(job.text.capacity())
        .saturating_add(layout_identity.as_ref().map_or(0, |identity| {
            identity
                .len()
                .saturating_add(2 * std::mem::size_of::<usize>())
        }))
        .saturating_add(
            job.sections
                .capacity()
                .saturating_mul(std::mem::size_of::<LayoutSection>()),
        )
        .saturating_add(
            glyphs
                .capacity()
                .saturating_mul(std::mem::size_of::<PlacedGlyph>()),
        )
        .saturating_add(
            cursors
                .capacity()
                .saturating_mul(std::mem::size_of::<Pos2>()),
        )
        .saturating_add(
            rows.capacity()
                .saturating_mul(std::mem::size_of::<TextRow>()),
        );
    // Arc font-family names may be shared; charging each reference is a safe
    // overestimate and keeps the retained cache within its stated budget.
    for family in job
        .sections
        .iter()
        .map(|section| &section.format.font_id.family)
        .chain(glyphs.iter().map(|glyph| &glyph.font_id.family))
    {
        if let FontFamily::Name(name) = family {
            bytes = bytes
                .saturating_add(name.len())
                .saturating_add(2 * std::mem::size_of::<usize>());
        }
    }
    bytes
}

fn valid_font_size(size: f32) -> f32 {
    if size.is_finite() {
        size.max(1.0)
    } else {
        14.0
    }
}

fn layout_text(job: LayoutJob) -> Galley {
    document::layout_plain(job)
}

struct SectionCursor {
    current: usize,
    ordered_disjoint: bool,
}
impl SectionCursor {
    fn new(sections: &[LayoutSection]) -> Self {
        let ordered_disjoint = sections
            .iter()
            .all(|section| section.byte_range.start <= section.byte_range.end)
            && sections
                .windows(2)
                .all(|pair| pair[0].byte_range.end <= pair[1].byte_range.start);
        Self {
            current: 0,
            ordered_disjoint,
        }
    }
    fn advance_to(&mut self, index: usize) {
        if self.ordered_disjoint && index > self.current {
            self.current = index;
        }
    }
    fn find(&mut self, sections: &[LayoutSection], byte: usize) -> Option<usize> {
        if !self.ordered_disjoint {
            return sections
                .iter()
                .position(|section| section.byte_range.contains(&byte));
        }
        if let Some(section) = sections.get(self.current) {
            if section.byte_range.contains(&byte) {
                return Some(self.current);
            }
            if byte < section.byte_range.start {
                return None;
            }
        }
        if let Some(next) = sections.get(self.current + 1)
            && next.byte_range.contains(&byte)
        {
            self.current += 1;
            return Some(self.current);
        }
        while let Some(section) = sections.get(self.current) {
            if section.byte_range.contains(&byte) {
                return Some(self.current);
            }
            if byte < section.byte_range.start {
                return None;
            }
            self.current += 1;
        }
        None
    }
}

// Font selection, glyph advances and pair kerning remain in this one shaper.
// Generic UI faces keep the font's pair kerning; checked frontend faces do not.
fn shape_text(job: LayoutJob) -> Galley {
    let max_size = job
        .sections
        .iter()
        .map(|section| valid_font_size(section.format.font_id.size))
        .reduce(f32::max)
        .unwrap_or(14.0);
    let line_height = job
        .sections
        .iter()
        .map(|section| crate::font::line_height(&section.format.font_id, section.format.italics))
        .reduce(f32::max)
        .unwrap_or(max_size * 1.25);
    let wrap = if job.wrap.max_width.is_nan() {
        f32::INFINITY
    } else {
        job.wrap.max_width.max(1.0)
    };
    let char_count = job.text.chars().count();
    let mut cursors = vec![Pos2::ZERO; char_count + 1];
    let mut glyphs = Vec::with_capacity(char_count);
    let mut rows = Vec::new();
    let mut row_start = 0;
    let mut glyph_start = 0;
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    let mut previous: Option<(&ab_glyph::FontArc, GlyphId, f32)> = None;
    let mut visible_chars = 0;
    let mut sections = SectionCursor::new(&job.sections);
    for (char_index, (byte, character)) in job.text.char_indices().enumerate() {
        if rows.len() >= job.wrap.max_rows {
            break;
        }
        if character == '\n' {
            cursors[char_index] = pos2(x, y);
            rows.push(TextRow {
                characters: row_start..char_index,
                glyphs: glyph_start..glyphs.len(),
                top: y,
                height: line_height,
                left: 0.0,
                width: x,
                newline: true,
                paint_min_y: 0.0,
                paint_max_y: 0.0,
            });
            row_start = char_index + 1;
            glyph_start = glyphs.len();
            x = 0.0;
            y += line_height;
            previous = None;
            cursors[char_index + 1] = pos2(x, y);
            visible_chars = char_index + 1;
            continue;
        }
        let section = sections.find(&job.sections, byte);
        let format = section.map(|index| &job.sections[index].format);
        let mut font_id = format.map_or_else(FontId::default, |format| format.font_id.clone());
        font_id.size = valid_font_size(font_id.size);
        let italic = format.is_some_and(|format| format.italics);
        let font = crate::font::font_for(&font_id, italic);
        let (advance, ascent, glyph_id) = if let Some(bitmap) =
            crate::font::bitmap_for(&font_id, italic)
        {
            (bitmap.advance(character), bitmap.ascent(), GlyphId(0))
        } else if let Some(font) = font {
            let scaled = font.as_scaled(font_id.size);
            let glyph_id = crate::font::glyph_for(&font_id, font, character);
            let advance = if character == '\t' {
                scaled.h_advance(crate::font::glyph_for(&font_id, font, ' ')) * 4.0
            } else if let Some(advance) = crate::font::unmapped_space(&font_id, font, character) {
                advance
            } else {
                scaled.h_advance(glyph_id)
            };
            (advance, scaled.ascent(), glyph_id)
        } else {
            (
                font_id.size * if character == '\t' { 2.4 } else { 0.6 },
                font_id.size * 0.8,
                GlyphId(0),
            )
        };
        let leading = section
            .filter(|index| job.sections[*index].byte_range.start == byte)
            .map_or(0.0, |index| job.sections[index].leading_space.max(0.0));
        // The original frontend draws checked system faces with GDI
        // TextOut/DrawText, which apply no pair kerning (#165/#171).
        // Modern menu faces keep their kerning.
        let pair_kerning =
            !matches!(font_id.family, FontFamily::Name(_)) || crate::font::menu::is_menu(&font_id);
        let mut kerning = font
            .zip(previous)
            .filter(|(font, (previous_font, _, size))| {
                pair_kerning && std::ptr::eq(*font, *previous_font) && *size == font_id.size
            })
            .map_or(0.0, |(font, (_, previous_id, _))| {
                font.as_scaled(font_id.size).kern(previous_id, glyph_id)
            });
        if x + leading + kerning + advance > wrap && x > 0.0 {
            rows.push(TextRow {
                characters: row_start..char_index,
                glyphs: glyph_start..glyphs.len(),
                top: y,
                height: line_height,
                left: 0.0,
                width: x,
                newline: false,
                paint_min_y: 0.0,
                paint_max_y: 0.0,
            });
            row_start = char_index;
            glyph_start = glyphs.len();
            x = 0.0;
            y += line_height;
            kerning = 0.0;
            if rows.len() >= job.wrap.max_rows {
                break;
            }
        }
        x += leading + kerning;
        cursors[char_index] = pos2(x, y);
        glyphs.push(PlacedGlyph {
            character,
            char_index,
            section,
            pos: pos2(x, y + ascent),
            top: y,
            advance,
            font_id: font_id.clone(),
            italic,
            line_height,
        });
        x += advance;
        cursors[char_index + 1] = pos2(x, y);
        previous = font.map(|font| (font, glyph_id, font_id.size));
        visible_chars = char_index + 1;
    }
    if rows.len() < job.wrap.max_rows {
        rows.push(TextRow {
            characters: row_start..visible_chars,
            glyphs: glyph_start..glyphs.len(),
            top: y,
            height: line_height,
            left: 0.0,
            width: x,
            newline: false,
            paint_min_y: 0.0,
            paint_max_y: 0.0,
        });
    }
    let width = rows.iter().map(|row| row.width).fold(0.0_f32, f32::max);
    for row in &mut rows {
        let offset = match job.halign {
            Align::Min => 0.0,
            Align::Center => (width - row.width) * 0.5,
            Align::Max => width - row.width,
        };
        row.left = offset;
        for glyph in &mut glyphs[row.glyphs.clone()] {
            glyph.pos.x += offset;
        }
    }
    if !rows.is_empty() {
        for cursor in &mut cursors[..=visible_chars] {
            let row = ((cursor.y / line_height).round() as usize).min(rows.len() - 1);
            cursor.x += rows[row].left;
        }
    }
    let final_cursor = cursors.get(visible_chars).copied().unwrap_or(Pos2::ZERO);
    cursors[visible_chars..].fill(final_cursor);
    let ink_rect = Rect::NOTHING;
    let rect = Rect::from_min_size(
        Pos2::ZERO,
        vec2(width.max(ink_rect.max.x), line_height * rows.len() as f32),
    );
    Galley {
        job: Arc::new(job),
        rect,
        glyphs,
        ink_rect,
        cursors,
        rows,
        line_height,
        layout_identity: None,
    }
}

fn text_ink_rect(glyphs: &[PlacedGlyph]) -> Rect {
    let mut ink_rect = Rect::NOTHING;
    for glyph in glyphs {
        if glyph.character.is_control() {
            continue;
        }
        if let Some(bitmap) = crate::font::bitmap_for(&glyph.font_id, glyph.italic) {
            if let Some([left, top, right, bottom]) = bitmap.ink_bounds(glyph.character) {
                let scale = bitmap.scale();
                let origin = pos2(glyph.pos.x, glyph.pos.y - bitmap.ascent());
                ink_rect = ink_rect.union(Rect::from_min_max(
                    origin + vec2(left as f32 * scale, top as f32 * scale),
                    origin + vec2(right as f32 * scale, bottom as f32 * scale),
                ));
            }
            continue;
        }
        if let Some(font) = crate::font::font_for(&glyph.font_id, glyph.italic) {
            if crate::font::unmapped_space(&glyph.font_id, font, glyph.character).is_some() {
                continue;
            }
            let id = crate::font::glyph_for(&glyph.font_id, font, glyph.character);
            if let Some(outline) = font.outline_glyph(
                id.with_scale_and_position(glyph.font_id.size, point(glyph.pos.x, glyph.pos.y)),
            ) {
                let bounds = outline.px_bounds();
                ink_rect = ink_rect.union(Rect::from_min_max(
                    pos2(bounds.min.x, bounds.min.y),
                    pos2(bounds.max.x, bounds.max.y),
                ));
            }
        }
    }
    ink_rect
}

#[cfg(test)]
mod tests;
