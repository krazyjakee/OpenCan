//! Bounded paragraph geometry over the existing shared font shaper.
//! Source bytes, scalar indices and section identities are never rewritten.
use super::*;
use std::fmt;

const MAX_TEXT_BYTES: usize = 64 * 1024;
const MAX_PARAGRAPHS: usize = 2048;
const MAX_TAB_STOPS: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphLayout {
    pub byte_range: Range<usize>,
    pub alignment: Align,
    pub left_indent: f32,
    pub right_indent: f32,
    pub first_line_indent: f32,
    pub space_before: f32,
    pub space_after: f32,
    /// Positive, increasing offsets from the document content's x origin.
    /// These stay independent of hanging/first-line paragraph indentation.
    pub tab_stops: Vec<f32>,
    /// Regular tab interval after explicit stops, from document content x=0.
    pub default_tab_width: f32,
}

impl ParagraphLayout {
    pub fn new(byte_range: Range<usize>) -> Self {
        Self {
            byte_range,
            alignment: Align::Min,
            left_indent: 0.0,
            right_indent: 0.0,
            first_line_indent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            tab_stops: Vec::new(),
            default_tab_width: 48.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentLayoutError {
    TextLimit,
    ParagraphLimit,
    InvalidWidth,
    InvalidParagraphRange { paragraph: usize },
    InvalidParagraphMetrics { paragraph: usize },
    InvalidTabStops { paragraph: usize },
    InvalidSection { section: usize },
    IdentityLimit,
    NonfiniteGeometry,
}

impl fmt::Display for DocumentLayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Invalid document layout: {self:?}")
    }
}
impl std::error::Error for DocumentLayoutError {}

impl Fonts {
    pub fn layout_document(
        &mut self,
        job: LayoutJob,
        paragraphs: &[ParagraphLayout],
    ) -> Result<Arc<Galley>, DocumentLayoutError> {
        validate(&job, paragraphs)?;
        let key = match CPU_LAYOUT_CACHE.with(|cache| {
            cache
                .borrow_mut()
                .probe(|bytes| write_document_key(&job, paragraphs, bytes))
        }) {
            ProbeResult::Hit(cached) => return Ok(cached),
            ProbeResult::Miss(key) => key,
            ProbeResult::Uncacheable => return Err(DocumentLayoutError::IdentityLimit),
        };
        let mut galley = reflow(job, paragraphs);
        if !galley.rect.is_finite()
            || galley
                .cursors
                .iter()
                .any(|point| !point.x.is_finite() || !point.y.is_finite())
            || galley.glyphs.iter().any(|glyph| {
                !glyph.pos.x.is_finite()
                    || !glyph.pos.y.is_finite()
                    || !glyph.advance.is_finite()
                    || !glyph.line_height.is_finite()
            })
        {
            return Err(DocumentLayoutError::NonfiniteGeometry);
        }
        galley.layout_identity = Some(key.clone());
        let galley = Arc::new(galley);
        CPU_LAYOUT_CACHE.with(|cache| cache.borrow_mut().insert(key, galley.clone()));
        Ok(galley)
    }
}

fn validate(job: &LayoutJob, paragraphs: &[ParagraphLayout]) -> Result<(), DocumentLayoutError> {
    if job.text.len() > MAX_TEXT_BYTES {
        return Err(DocumentLayoutError::TextLimit);
    }
    if paragraphs.len() > MAX_PARAGRAPHS {
        return Err(DocumentLayoutError::ParagraphLimit);
    }
    if !job.wrap.max_width.is_finite() || job.wrap.max_width <= 0.0 {
        return Err(DocumentLayoutError::InvalidWidth);
    }
    let mut end = 0;
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let range = &paragraph.byte_range;
        if range.start != end
            || range.end < range.start
            || range.end > job.text.len()
            || !job.text.is_char_boundary(range.start)
            || !job.text.is_char_boundary(range.end)
        {
            return Err(DocumentLayoutError::InvalidParagraphRange { paragraph: index });
        }
        end = range.end;
        let values = [
            paragraph.left_indent,
            paragraph.right_indent,
            paragraph.first_line_indent,
            paragraph.space_before,
            paragraph.space_after,
            paragraph.default_tab_width,
        ];
        let left = paragraph.left_indent + paragraph.first_line_indent;
        let right = job.wrap.max_width - paragraph.right_indent;
        if values.iter().any(|value| !value.is_finite())
            || paragraph.left_indent < 0.0
            || paragraph.right_indent < 0.0
            || paragraph.space_before < 0.0
            || paragraph.space_after < 0.0
            || paragraph.default_tab_width <= 0.0
            || !left.is_finite()
            || !right.is_finite()
            || right <= left
            || right <= paragraph.left_indent
        {
            return Err(DocumentLayoutError::InvalidParagraphMetrics { paragraph: index });
        }
        if paragraph.tab_stops.len() > MAX_TAB_STOPS
            || paragraph
                .tab_stops
                .iter()
                .any(|stop| !stop.is_finite() || *stop <= 0.0)
            || paragraph
                .tab_stops
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return Err(DocumentLayoutError::InvalidTabStops { paragraph: index });
        }
    }
    if end != job.text.len() {
        return Err(DocumentLayoutError::InvalidParagraphRange {
            paragraph: paragraphs.len(),
        });
    }
    if job.sections.len() > 4096 {
        return Err(DocumentLayoutError::IdentityLimit);
    }
    for (index, section) in job.sections.iter().enumerate() {
        if section.byte_range.start > section.byte_range.end
            || section.byte_range.end > job.text.len()
            || !job.text.is_char_boundary(section.byte_range.start)
            || !job.text.is_char_boundary(section.byte_range.end)
            || !section.leading_space.is_finite()
            || !crate::font::line_height(
                &FontId {
                    size: valid_font_size(section.format.font_id.size),
                    family: section.format.font_id.family.clone(),
                },
                section.format.italics,
            )
            .is_finite()
        {
            return Err(DocumentLayoutError::InvalidSection { section: index });
        }
    }
    Ok(())
}

fn write_document_key(
    job: &LayoutJob,
    paragraphs: &[ParagraphLayout],
    bytes: &mut Vec<u8>,
) -> bool {
    if !write_layout_job_bytes(b"w2-document-layout-v1\0", job, bytes) {
        return false;
    }
    bytes.extend_from_slice(&(paragraphs.len() as u64).to_le_bytes());
    for paragraph in paragraphs {
        bytes.extend_from_slice(&(paragraph.byte_range.start as u64).to_le_bytes());
        bytes.extend_from_slice(&(paragraph.byte_range.end as u64).to_le_bytes());
        bytes.push(match paragraph.alignment {
            Align::Min => 0,
            Align::Center => 1,
            Align::Max => 2,
        });
        for value in [
            paragraph.left_indent,
            paragraph.right_indent,
            paragraph.first_line_indent,
            paragraph.space_before,
            paragraph.space_after,
            paragraph.default_tab_width,
        ] {
            bytes.extend_from_slice(&value.to_bits().to_le_bytes());
        }
        bytes.extend_from_slice(&(paragraph.tab_stops.len() as u64).to_le_bytes());
        for stop in &paragraph.tab_stops {
            bytes.extend_from_slice(&stop.to_bits().to_le_bytes());
        }
        if bytes.len() > LAYOUT_CACHE_KEY_BYTES {
            return false;
        }
    }
    bytes.len() <= LAYOUT_CACHE_KEY_BYTES
}

/// Generic widgets use the same reflow, with their historical unlimited-width
/// API. Public documents require finite width; ordinary no-wrap labels do not.
pub(super) fn layout_plain(job: LayoutJob) -> Galley {
    let mut paragraphs = vec![ParagraphLayout::new(0..job.text.len())];
    if job.text.ends_with('\n') {
        paragraphs.push(ParagraphLayout::new(job.text.len()..job.text.len()));
    }
    // Generic labels keep the existing shaped four-space tab advance.
    for paragraph in &mut paragraphs {
        paragraph.default_tab_width = 0.0;
    }
    let mut galley = reflow(job, &paragraphs);
    if galley.job.halign == Align::Min {
        return galley;
    }
    // Ordinary labels historically align within their longest actual row;
    // documents instead align against each paragraph's explicit content width.
    let width = galley
        .rows
        .iter()
        .map(|row| row.width)
        .fold(0.0_f32, f32::max);
    let row_count = galley.rows.len();
    for (index, row) in galley.rows.iter_mut().enumerate() {
        let offset = match galley.job.halign {
            Align::Min => 0.0,
            Align::Center => (width - row.width) * 0.5,
            Align::Max => width - row.width,
        };
        row.left += offset;
        for glyph in &mut galley.glyphs[row.glyphs.clone()] {
            glyph.pos.x += offset;
        }
        for cursor in &mut galley.cursors[row.characters.clone()] {
            cursor.x += offset;
        }
        if row.newline || index + 1 == row_count {
            galley.cursors[row.characters.end].x += offset;
        }
    }
    galley.prepare_paint_rows();
    galley.rect.max.x = width.max(galley.ink_rect.max.x);
    galley
}

struct Unit {
    character: char,
    glyph: Option<PlacedGlyph>,
    gap: f32,
    leading: f32,
    height: f32,
}

fn shaped_units(job: &LayoutJob) -> (Vec<Unit>, Vec<usize>) {
    let mut shaping_job = job.clone();
    shaping_job.wrap.max_width = f32::INFINITY;
    shaping_job.wrap.max_rows = usize::MAX;
    shaping_job.halign = Align::Min;
    let shaped = shape_text(shaping_job);
    let mut glyphs = shaped.glyphs.into_iter().peekable();
    let mut previous: Option<(f32, f32)> = None;
    let mut units = Vec::with_capacity(job.text.chars().count());
    let mut bytes = Vec::with_capacity(units.capacity() + 1);
    let mut sections = SectionCursor::new(&job.sections);
    for (char_index, (byte, character)) in job.text.char_indices().enumerate() {
        bytes.push(byte);
        let glyph = if glyphs
            .peek()
            .is_some_and(|glyph| glyph.char_index == char_index)
        {
            glyphs.next()
        } else {
            None
        };
        let section = glyph
            .as_ref()
            .and_then(|glyph| glyph.section)
            .or_else(|| sections.find(&job.sections, byte));
        if let Some(index) = section {
            sections.advance_to(index);
        }
        let mut font_id = glyph.as_ref().map_or_else(
            || {
                section.map_or_else(FontId::default, |index| {
                    job.sections[index].format.font_id.clone()
                })
            },
            |glyph| glyph.font_id.clone(),
        );
        font_id.size = valid_font_size(font_id.size);
        let italic = glyph.as_ref().map_or_else(
            || section.is_some_and(|index| job.sections[index].format.italics),
            |glyph| glyph.italic,
        );
        let leading = section
            .filter(|index| job.sections[*index].byte_range.start == byte)
            .map_or(0.0, |index| job.sections[index].leading_space.max(0.0));
        let gap = glyph.as_ref().map_or(0.0, |glyph| {
            previous
                .filter(|(_, top)| *top == glyph.top)
                .map_or(glyph.pos.x, |(right, _)| glyph.pos.x - right)
        });
        previous = glyph
            .as_ref()
            .map(|glyph| (glyph.pos.x + glyph.advance, glyph.top));
        units.push(Unit {
            character,
            glyph,
            gap,
            leading,
            height: crate::font::line_height(&font_id, italic),
        });
    }
    bytes.push(job.text.len());
    (units, bytes)
}

fn step(unit: &Unit, x: f32, first: bool, paragraph: &ParagraphLayout) -> (f32, f32) {
    let start = x + if first { unit.leading } else { unit.gap };
    let advance = unit.glyph.as_ref().map_or(0.0, |glyph| glyph.advance);
    let end = if unit.character == '\t' {
        paragraph
            .tab_stops
            .iter()
            .copied()
            .find(|stop| *stop > start)
            .unwrap_or_else(|| {
                if paragraph.default_tab_width > 0.0 {
                    ((start / paragraph.default_tab_width).floor() + 1.0)
                        * paragraph.default_tab_width
                } else {
                    start + advance
                }
            })
    } else {
        start + advance
    };
    (start, end)
}

fn line_end(
    units: &[Unit],
    start: usize,
    limit: usize,
    left: f32,
    right: f32,
    paragraph: &ParagraphLayout,
    anywhere: bool,
) -> usize {
    let mut x = left;
    let mut boundary = None;
    for index in start..limit {
        let (_, end) = step(&units[index], x, index == start, paragraph);
        if end > right && index > start && (anywhere || !units[index].character.is_whitespace()) {
            if anywhere {
                return index;
            }
            if let Some(boundary) = boundary {
                return boundary;
            }
            // An indivisible word may overflow. Preserve it and its trailing
            // separators; the next word starts a fresh row with no inserted text.
            let mut end = index + 1;
            while end < limit && !units[end].character.is_whitespace() {
                end += 1;
            }
            while end < limit && units[end].character.is_whitespace() {
                end += 1;
            }
            return end;
        }
        x = end;
        if units[index].character.is_whitespace() {
            boundary = Some(index + 1);
        }
    }
    limit
}

struct Reflow {
    glyphs: Vec<PlacedGlyph>,
    cursors: Vec<Pos2>,
    rows: Vec<TextRow>,
    y: f32,
    width: f32,
    height: f32,
    terminal_height: f32,
}

impl Reflow {
    fn row(
        &mut self,
        units: &[Unit],
        range: Range<usize>,
        newline: bool,
        left: f32,
        right: f32,
        paragraph: &ParagraphLayout,
    ) {
        let glyph_start = self.glyphs.len();
        let mut x = left;
        let mut height = units[range.clone()]
            .iter()
            .map(|unit| unit.height)
            .reduce(f32::max)
            .unwrap_or_else(|| {
                units
                    .get(range.start)
                    .map_or(self.terminal_height, |unit| unit.height)
            });
        if newline && let Some(unit) = units.get(range.end) {
            height = height.max(unit.height);
        }
        for index in range.clone() {
            let unit = &units[index];
            let (start, end) = step(unit, x, index == range.start, paragraph);
            self.cursors[index] = pos2(start, self.y);
            if let Some(source) = &unit.glyph {
                let mut glyph = source.clone();
                glyph.pos = pos2(start, self.y + (source.pos.y - source.top));
                glyph.top = self.y;
                // Reflow moves ordinary glyphs without reshaping their measured
                // advances. Subtracting translated endpoints can lose an ulp.
                if unit.character == '\t' {
                    glyph.advance = end - start;
                }
                glyph.line_height = height;
                self.glyphs.push(glyph);
            }
            x = end;
            self.cursors[index + 1] = pos2(x, self.y);
        }
        self.cursors[range.end] = pos2(x, self.y);
        let width = x - left;
        let extra = if right.is_finite() {
            right - left - width
        } else {
            0.0
        };
        let offset = match paragraph.alignment {
            Align::Min => 0.0,
            Align::Center => extra * 0.5,
            Align::Max => extra,
        };
        for cursor in &mut self.cursors[range.start..=range.end] {
            cursor.x += offset;
        }
        for glyph in &mut self.glyphs[glyph_start..] {
            glyph.pos.x += offset;
        }
        self.rows.push(TextRow {
            characters: range,
            glyphs: glyph_start..self.glyphs.len(),
            top: self.y,
            height,
            left: left + offset,
            width,
            newline,
            paint_min_y: 0.0,
            paint_max_y: 0.0,
        });
        self.width = self.width.max(x + offset);
        self.height = self.height.max(height);
        self.y += height;
    }
}

fn reflow(job: LayoutJob, paragraphs: &[ParagraphLayout]) -> Galley {
    let (units, bytes) = shaped_units(&job);
    // A document consumer may restore/change style after its final LF. An
    // explicit zero-length terminal section carries that current style without
    // inventing a character, changing bytes, or borrowing the previous LF face.
    let terminal_height = job
        .sections
        .iter()
        .rev()
        .find(|section| {
            section.byte_range.start == job.text.len() && section.byte_range.end == job.text.len()
        })
        .map_or_else(
            || {
                units.last().map_or_else(
                    || crate::font::line_height(&FontId::default(), false),
                    |unit| unit.height,
                )
            },
            |section| {
                let mut font_id = section.format.font_id.clone();
                font_id.size = valid_font_size(font_id.size);
                crate::font::line_height(&font_id, section.format.italics)
            },
        );
    let mut flow = Reflow {
        glyphs: Vec::with_capacity(units.len()),
        cursors: vec![Pos2::ZERO; units.len() + 1],
        rows: Vec::new(),
        y: 0.0,
        width: 0.0,
        height: 0.0,
        terminal_height,
    };
    let right_edge = if job.wrap.max_width.is_nan() {
        f32::INFINITY
    } else {
        job.wrap.max_width.max(1.0)
    };
    let mut visible = 0;
    'paragraphs: for paragraph in paragraphs {
        flow.y += paragraph.space_before;
        let mut start = bytes
            .binary_search(&paragraph.byte_range.start)
            .expect("validated paragraph start");
        let limit = bytes
            .binary_search(&paragraph.byte_range.end)
            .expect("validated paragraph end");
        let mut first = true;
        loop {
            let segment_end = (start..limit)
                .find(|index| units[*index].character == '\n')
                .unwrap_or(limit);
            let newline = segment_end < limit;
            loop {
                if flow.rows.len() >= job.wrap.max_rows {
                    break 'paragraphs;
                }
                let left = paragraph.left_indent
                    + if first {
                        paragraph.first_line_indent
                    } else {
                        0.0
                    };
                let right = right_edge - paragraph.right_indent;
                let end = line_end(
                    &units,
                    start,
                    segment_end,
                    left,
                    right,
                    paragraph,
                    job.wrap.break_anywhere,
                );
                flow.row(
                    &units,
                    start..end,
                    newline && end == segment_end,
                    left,
                    right,
                    paragraph,
                );
                visible = end;
                first = false;
                start = end;
                if start == segment_end {
                    break;
                }
            }
            if !newline {
                break;
            }
            start += 1;
            visible = start;
            flow.cursors[start] = pos2(paragraph.left_indent, flow.y);
            if start == limit {
                break;
            }
        }
        flow.y += paragraph.space_after;
    }
    let final_cursor = flow.cursors[visible];
    flow.cursors[visible..].fill(final_cursor);
    let mut galley = Galley {
        job: Arc::new(job),
        rect: Rect::from_min_size(Pos2::ZERO, vec2(flow.width, flow.y)),
        glyphs: flow.glyphs,
        ink_rect: Rect::NOTHING,
        cursors: flow.cursors,
        rows: flow.rows,
        line_height: flow.height.max(1.0),
        layout_identity: None,
    };
    galley.prepare_paint_rows();
    galley.rect.max.x = flow.width.max(galley.ink_rect.max.x);
    galley
}

#[cfg(test)]
mod tests;
