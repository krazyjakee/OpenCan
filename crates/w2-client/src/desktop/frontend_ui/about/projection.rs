//! Checked document-to-viewport projection. UTF-8 text remains the immutable
//! parser output: paragraph geometry never inserts spaces, bullets or newlines.
use crate::frontend_menu::document::{Alignment, Document, FontRecord, TextStyle};
use std::ops::Range;

pub(super) struct Run<'a> {
    pub byte_range: Range<usize>,
    pub style: TextStyle,
    pub font: Option<&'a FontRecord>,
}

pub(super) struct Paragraph<'a> {
    /// Includes the separating LF, except for the final source paragraph.
    pub byte_range: Range<usize>,
    pub alignment: Alignment,
    pub format: &'a crate::frontend_menu::document::ParagraphFormat,
}

pub(super) struct Projection<'a> {
    pub text: &'a str,
    pub runs: Vec<Run<'a>>,
    pub paragraphs: Vec<Paragraph<'a>>,
    pub default_tab_twips: i32,
}

impl<'a> Projection<'a> {
    pub(super) fn new(document: &'a Document) -> Result<Self, String> {
        if document.text.len() > crate::frontend_menu::document::MAX_DOCUMENT_BYTES
            || document.paragraphs.is_empty()
            || document.paragraphs.len() > 2048
        {
            return Err("About document exceeds its layout bound.".to_owned());
        }
        let mut runs = Vec::new();
        let mut paragraphs = Vec::with_capacity(document.paragraphs.len());
        let mut offset = 0_usize;
        for (index, paragraph) in document.paragraphs.iter().enumerate() {
            let start = offset;
            let body_end = offset
                .checked_add(paragraph.text.len())
                .ok_or("About paragraph range overflows.")?;
            if document.text.get(offset..body_end) != Some(paragraph.text.as_str()) {
                return Err("About paragraph does not match its retained text.".to_owned());
            }
            for run in &paragraph.runs {
                let end = offset
                    .checked_add(run.text.len())
                    .ok_or("About run range overflows.")?;
                if end > body_end || document.text.get(offset..end) != Some(run.text.as_str()) {
                    return Err("About text run does not match its retained paragraph.".to_owned());
                }
                let font = document
                    .fonts
                    .iter()
                    .find(|font| font.index == run.style.font);
                if font.is_none() && !(document.fonts.is_empty() && run.style.font == 0) {
                    return Err("About text run has no retained font record.".to_owned());
                }
                runs.push(Run {
                    byte_range: offset..end,
                    style: run.style,
                    font,
                });
                offset = end;
            }
            if offset != body_end {
                return Err("About paragraph has incomplete text runs.".to_owned());
            }
            if index + 1 < document.paragraphs.len() {
                if document.text.as_bytes().get(offset) != Some(&b'\n') {
                    return Err(
                        "About paragraph separator does not match its retained text.".to_owned(),
                    );
                }
                let style = paragraph.terminal_style;
                let font = document.fonts.iter().find(|font| font.index == style.font);
                if font.is_none() && !(document.fonts.is_empty() && style.font == 0) {
                    return Err("About paragraph separator has no retained font record.".to_owned());
                }
                runs.push(Run {
                    byte_range: offset..offset + 1,
                    style,
                    font,
                });
                offset += 1;
            } else {
                // A final empty row (or formatting after the last visible
                // character) retains the source's active face and height.
                // An empty section changes no text or selection indices.
                let style = paragraph.terminal_style;
                let font = document.fonts.iter().find(|font| font.index == style.font);
                if font.is_none() && !(document.fonts.is_empty() && style.font == 0) {
                    return Err("About final paragraph has no retained font record.".to_owned());
                }
                runs.push(Run {
                    byte_range: offset..offset,
                    style,
                    font,
                });
            }
            paragraphs.push(Paragraph {
                byte_range: start..offset,
                alignment: paragraph.alignment,
                format: &paragraph.format,
            });
        }
        if offset != document.text.len() {
            return Err("About paragraph ranges do not cover its retained text.".to_owned());
        }
        Ok(Self {
            text: &document.text,
            runs,
            paragraphs,
            default_tab_twips: document.default_tab_twips,
        })
    }
}
