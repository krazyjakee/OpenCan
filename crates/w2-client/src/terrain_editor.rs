//! Retained terrain editing transactions. Generation and raster compatibility
//! primitives belong to w2-terrain; no match random stream is used here.

use crate::editor_history::History;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use w2_assets::AssetPath;
use w2_formats::image::ImageDepth;
use w2_formats::landscape::LandscapeRecord;
use w2_terrain::{HEIGHT, MonoImage, TerrainKind, WIDTH};

mod codec;
pub use codec::NATIVE_HEADER as SAVED_TERRAIN_HEADER;
pub use codec::{FILE_NAME, MAX_SAVED_BYTES, TerrainSave};
mod text_code;
use crate::StringErr;
pub use text_code::{MAX_CODE_TEXT_BYTES, TerrainCodeProfile, TerrainCodeProvenance};
mod variations;

#[cfg(test)]
pub(crate) mod fixture;

pub const MASK_BYTES: usize = WIDTH * HEIGHT / 8;
pub const MAX_LANDSCAPE_BYTES: usize = 6 * 1024 * 1024;
const MAX_HISTORY: usize = 32;
const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainSettings {
    pub shape_seed: u32,
    pub kind: TerrainKind,
    pub decoration_seed: u32,
    pub object_amount: u8,
    pub roughness: [u8; 2],
    pub border_scalar: u32,
    /// Retain the edited grafitti input independently of decorated output.
    pub use_drawing: bool,
    pub theme: String,
    pub water: String,
}

impl TerrainSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.object_amount > 100 || self.roughness.iter().any(|value| *value > 100) {
            return Err("Terrain amount and roughness must be between 0 and 100.".to_owned());
        }
        for name in [&self.theme, &self.water] {
            if name.len() > 255 || name.is_empty() {
                return Err("Choose a theme and water directory of at most 255 bytes.".to_owned());
            }
            AssetPath::parse(name).string_err()?;
        }
        Ok(())
    }

    /// Numeric legacy shape codes preserve all bits except the explicit kind
    /// bit. No alphabetic, hexadecimal or other unverified code format is guessed.
    pub fn set_code(&mut self, text: &str) -> Result<(), String> {
        let code = parse_code(text)?;
        self.shape_seed = code;
        self.kind = if code & 1 == 0 {
            TerrainKind::Open
        } else {
            TerrainKind::Cavern
        };
        Ok(())
    }

    ///Original canonical text changes the raw shape/roughness only. Its kind
    ///and decoration remain independently selected, as in frontend44831e.
    pub fn set_canonical_code(&mut self, text: &str) -> Result<(), String> {
        let code = w2_content::parse_canonical_terrain_code(text.as_bytes()).string_err()?;
        self.shape_seed = code.shape_seed;
        self.roughness = code.roughness;
        Ok(())
    }

    ///The proved original byte fold for representable ASCII input. A platform
    ///code page for non-ASCII edit text is not guessed; no lossy replacement.
    pub fn set_text_code(&mut self, text: &str) -> Result<(), String> {
        let code = TerrainCodeProvenance::parse_text(text)?;
        self.shape_seed = code.resolved();
        self.roughness = code
            .roughness
            .expect("original text always supplies roughness");
        Ok(())
    }

    pub fn set_windows1252_code(&mut self, text: &str) -> Result<(), String> {
        let code = TerrainCodeProvenance::parse_windows1252(text)?;
        self.shape_seed = code.resolved();
        self.roughness = code
            .roughness
            .expect("original text always supplies roughness");
        Ok(())
    }

    pub fn canonical_code(&self) -> String {
        let bytes = w2_content::format_canonical_terrain_code(w2_content::CanonicalTerrainCode {
            shape_seed: self.shape_seed,
            roughness: self.roughness,
        });
        //The recovered formatter emits ASCII hexadecimal digits only.
        String::from_utf8(bytes.to_vec()).expect("canonical terrain code is ASCII")
    }

    pub fn code(&self) -> u32 {
        w2_terrain::Request::shape_code(self.shape_seed, self.kind)
    }

    /// The accepted arithmetic profile is supplied by the generator owner.
    pub fn request(
        &self,
        mode: w2_terrain::Mode,
        math_profile: w2_terrain::MathProfile,
    ) -> w2_terrain::Request {
        w2_terrain::Request {
            mode,
            math_profile,
            shape_seed: self.code(),
            decoration_seed: self.decoration_seed,
            object_amount: self.object_amount,
            roughness: self.roughness,
            border_scalar: self.border_scalar,
        }
    }
}

pub fn parse_code(text: &str) -> Result<u32, String> {
    w2_content::parse_numeric_terrain_code(text).string_err()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainDocument {
    settings: TerrainSettings,
    landscape: Arc<[u8]>,
    drawing: Arc<[u8]>,
    needs_render: bool,
    code_provenance: Option<TerrainCodeProvenance>,
    generation_preference: Option<u8>,
}

impl TerrainDocument {
    pub fn from_drawing(image: &MonoImage, mut settings: TerrainSettings) -> Result<Self, String> {
        settings.validate()?;
        if image.width as usize != WIDTH
            || image.height as usize != HEIGHT
            || image.rows.len() != MASK_BYTES
        {
            return Err("Imported terrain drawings must be exactly 1920×696.".to_owned());
        }
        settings.use_drawing = true;
        Ok(Self {
            settings,
            landscape: Arc::from([]),
            drawing: Arc::from(image.rows.as_slice()),
            needs_render: true,
            code_provenance: None,
            generation_preference: None,
        })
    }
    pub fn from_landscape(bytes: Arc<[u8]>, settings: TerrainSettings) -> Result<Self, String> {
        settings.validate()?;
        if bytes.len() > MAX_LANDSCAPE_BYTES {
            return Err("Terrain landscape exceeds the editor's six MiB limit.".to_owned());
        }
        let drawing = {
            let record = LandscapeRecord::parse(&bytes).string_err()?;
            if record.opaque_scalar != settings.border_scalar {
                return Err("Terrain settings and stored border scalar disagree. Previous terrain retained.".to_owned());
            }
            if record.images[0].width as usize != WIDTH
                || record.images[0].height as usize != HEIGHT
                || record.images[0].depth != ImageDepth::Indexed8
                || record.images[1].width as usize != WIDTH
                || record.images[1].height as usize != HEIGHT
                || record.images[1].depth != ImageDepth::Mono1
                || record.images[1].rows.len() != MASK_BYTES
            {
                return Err("The terrain editor requires a complete 1920×696 indexed landscape and mono mask.".to_owned());
            }
            let colors = record.images[0]
                .palette
                .as_ref()
                .map_or(0, |palette| palette.len());
            if record.images[0]
                .rows
                .iter()
                .any(|index| usize::from(*index) > colors)
            {
                return Err("Terrain colors require a complete embedded palette. Previous terrain retained.".to_owned());
            }
            crate::terrain_source::TerrainSource::parse(&bytes).string_err()?;
            Arc::from(record.images[1].rows)
        };
        Ok(Self {
            settings,
            landscape: bytes,
            drawing,
            needs_render: false,
            code_provenance: None,
            generation_preference: None,
        })
    }

    /// Frontend447058's separate retained kind preference:0 draws a kind,
    ///2 forces Cavern, other nonzero values use the non-Cavern boundary.
    /// Legacy/imported records can have unknown controller provenance.
    pub fn generation_preference(&self) -> Option<u8> {
        self.generation_preference
    }
    pub fn with_generation_preference(mut self, preference: Option<u8>) -> Self {
        self.generation_preference = preference;
        self
    }

    pub fn settings(&self) -> &TerrainSettings {
        &self.settings
    }
    pub fn landscape(&self) -> &Arc<[u8]> {
        &self.landscape
    }
    pub fn drawing(&self) -> &[u8] {
        &self.drawing
    }
    pub fn needs_render(&self) -> bool {
        self.needs_render
    }
    pub fn identity(&self) -> [u8; 32] {
        Sha256::digest(&self.landscape).into()
    }
    pub fn drawing_image(&self) -> MonoImage {
        MonoImage {
            width: WIDTH as u16,
            height: HEIGHT as u16,
            rows: self.drawing.to_vec(),
        }
    }

    pub fn bit(&self, x: usize, y: usize) -> bool {
        x < WIDTH && y < HEIGHT && self.drawing[y * (WIDTH / 8) + x / 8] & (1 << (x & 7)) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Paint,
    Erase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationTicket {
    pub serial: u64,
    pub revision: u64,
}

#[derive(Clone, Debug, Default)]
pub struct TerrainEditor {
    current: Option<TerrainDocument>,
    opening: Option<TerrainDocument>,
    durable: Option<TerrainDocument>,
    history: History<TerrainDocument, MAX_HISTORY>,
    revision: u64,
    serial: u64,
    pending: Option<GenerationTicket>,
    pending_code: Option<(GenerationTicket, TerrainCodeProvenance)>,
    stroke_start: Option<TerrainDocument>,
}

impl TerrainEditor {
    pub fn open(document: Option<TerrainDocument>) -> Self {
        Self {
            current: document.clone(),
            opening: document,
            ..Self::default()
        }
    }
    /// Reopening the same retained panel must not recycle a request identity.
    /// SourceWorker also guards its own lifecycle, independently of these IDs.
    pub fn reopen(&mut self, document: Option<TerrainDocument>) {
        let serial = self.serial;
        let revision = self.revision.saturating_add(1);
        let durable = self.durable.clone();
        *self = Self::open(document);
        self.serial = serial;
        self.revision = revision;
        self.durable = durable;
    }
    pub fn document(&self) -> Option<&TerrainDocument> {
        self.current.as_ref()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }
    pub fn unsaved(&self) -> bool {
        self.current != self.durable
    }
    pub fn pending(&self) -> Option<GenerationTicket> {
        self.pending
    }

    fn changed(&mut self) {
        self.revision = self.revision.saturating_add(1);
        self.pending = None;
        self.pending_code = None;
    }
    fn trim_history(&mut self) {
        // Count complete versions conservatively even where Arcs share storage.
        self.history.evict_oldest_while(|stack| {
            stack
                .iter()
                .map(|doc| doc.landscape.len() + doc.drawing.len())
                .sum::<usize>()
                > MAX_HISTORY_BYTES
        });
    }
    fn replace(&mut self, next: TerrainDocument) {
        let changed = match &mut self.current {
            Some(current) => self.history.commit(current, next),
            None => {
                self.current = Some(next);
                true
            }
        };
        if changed {
            self.trim_history();
            self.changed();
        }
    }
    pub fn select(&mut self, document: TerrainDocument) {
        self.end_stroke();
        self.replace(document);
    }
    pub fn edit_settings(&mut self, settings: TerrainSettings) -> Result<(), String> {
        settings.validate()?;
        let mut next = self
            .current
            .clone()
            .ok_or("Choose or generate terrain first.")?;
        if next.settings == settings {
            return Ok(());
        }
        if next.settings.kind != settings.kind {
            next.generation_preference = Some(if settings.kind == TerrainKind::Cavern {
                2
            } else {
                1
            });
        }
        next.settings = settings;
        if next
            .code_provenance
            .as_ref()
            .is_some_and(|code| !code.matches(&next.settings))
        {
            next.code_provenance = None;
        }
        next.needs_render = true;
        self.end_stroke();
        self.replace(next);
        Ok(())
    }
    pub fn import_drawing(&mut self, image: &MonoImage) -> Result<(), String> {
        if image.width as usize != WIDTH
            || image.height as usize != HEIGHT
            || image.rows.len() != MASK_BYTES
        {
            return Err("Imported terrain drawings must be exactly 1920×696.".to_owned());
        }
        let mut next = self
            .current
            .clone()
            .ok_or("Choose terrain and a theme before importing a drawing.")?;
        next.drawing = Arc::from(image.rows.as_slice());
        next.needs_render = true;
        next.settings.use_drawing = true;
        self.end_stroke();
        self.replace(next);
        Ok(())
    }
    pub fn begin_stroke(&mut self) -> Result<(), String> {
        if self.stroke_start.is_none() {
            self.stroke_start = Some(
                self.current
                    .clone()
                    .ok_or("Choose terrain before painting.")?,
            );
        }
        Ok(())
    }
    /// One bounded disk per sample. Continuous strokes interpolate in integer
    /// world coordinates; a dragged pointer cannot leave holes between samples.
    pub fn stroke(
        &mut self,
        from: [i32; 2],
        to: [i32; 2],
        radius: u16,
        brush: Brush,
    ) -> Result<(), String> {
        if radius == 0 || radius > 80 {
            return Err("Brush radius must be 1–80 terrain pixels.".to_owned());
        }
        self.begin_stroke()?;
        let clamp = |p: [i32; 2]| {
            [
                p[0].clamp(0, WIDTH as i32 - 1),
                p[1].clamp(0, HEIGHT as i32 - 1),
            ]
        };
        let from = clamp(from);
        let to = clamp(to);
        let steps = (to[0] - from[0]).abs().max((to[1] - from[1]).abs()).max(1);
        let doc = self.current.as_mut().unwrap();
        let rows = Arc::make_mut(&mut doc.drawing);
        let mut changed = false;
        let r = i32::from(radius);
        for step in 0..=steps {
            let x = from[0] + (to[0] - from[0]) * step / steps;
            let y = from[1] + (to[1] - from[1]) * step / steps;
            for py in (y - r).max(0)..=(y + r).min(HEIGHT as i32 - 1) {
                for px in (x - r).max(0)..=(x + r).min(WIDTH as i32 - 1) {
                    if (px - x) * (px - x) + (py - y) * (py - y) <= r * r {
                        let at = py as usize * (WIDTH / 8) + px as usize / 8;
                        let bit = 1 << (px as usize & 7);
                        let before = rows[at];
                        match brush {
                            Brush::Paint => rows[at] |= bit,
                            Brush::Erase => rows[at] &= !bit,
                        }
                        changed |= before != rows[at];
                    }
                }
            }
        }
        if changed {
            doc.needs_render = true;
            doc.settings.use_drawing = true;
            self.changed();
        }
        Ok(())
    }
    pub fn end_stroke(&mut self) {
        if let Some(previous) = self.stroke_start.take()
            && self.current.as_ref() != Some(&previous)
        {
            self.history.push(previous);
            self.trim_history();
        }
    }
    pub fn undo(&mut self) -> bool {
        self.step(true)
    }
    pub fn redo(&mut self) -> bool {
        self.step(false)
    }
    fn step(&mut self, undo: bool) -> bool {
        self.end_stroke();
        let Some(current) = self.current.as_mut() else {
            return false;
        };
        let stepped = if undo {
            self.history.undo(current)
        } else {
            self.history.redo(current)
        };
        if stepped {
            self.trim_history();
            self.changed();
        }
        stepped
    }
    pub fn begin_generation(&mut self) -> Result<GenerationTicket, String> {
        self.end_stroke();
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or("Terrain request identities exhausted.")?;
        let ticket = GenerationTicket {
            serial: self.serial,
            revision: self.revision,
        };
        self.pending = Some(ticket);
        self.pending_code = None;
        Ok(ticket)
    }

    pub fn complete_render_with_preference(
        &mut self,
        ticket: GenerationTicket,
        bytes: Arc<[u8]>,
        settings: TerrainSettings,
        drawing: Option<&MonoImage>,
        preference: Option<u8>,
    ) -> Result<bool, String> {
        if self.pending != Some(ticket) || self.revision != ticket.revision {
            return Ok(false);
        }
        let mut next = TerrainDocument::from_landscape(bytes, settings)?;
        next.generation_preference = preference.or_else(|| {
            self.current
                .as_ref()
                .and_then(|document| document.generation_preference)
        });
        if let Some((owner, code)) = &self.pending_code {
            if *owner != ticket || !code.matches(next.settings()) {
                return Err(
                    "Generated terrain and its source code disagree. Previous terrain retained."
                        .to_owned(),
                );
            }
            next.code_provenance = Some(code.clone());
        } else {
            next.code_provenance = self
                .current
                .as_ref()
                .and_then(|document| document.code_provenance.as_ref())
                .filter(|code| code.matches(next.settings()))
                .cloned();
        }
        if let Some(image) = drawing {
            if image.width as usize != WIDTH
                || image.height as usize != HEIGHT
                || image.rows.len() != MASK_BYTES
            {
                return Err("Generated terrain retained an invalid source drawing.".to_owned());
            }
            next.drawing = Arc::from(image.rows.as_slice());
        }
        self.pending = None;
        self.replace(next);
        Ok(true)
    }
    pub fn cancel_job(&mut self) {
        self.pending = None;
        self.pending_code = None;
    }
    pub fn checked_landscape(&self) -> Result<Arc<[u8]>, String> {
        let doc = self
            .current
            .as_ref()
            .ok_or("Choose or generate terrain first.")?;
        if doc.needs_render {
            return Err("Update the edited terrain preview before applying or saving.".to_owned());
        }
        Ok(Arc::clone(&doc.landscape))
    }
    pub fn saved(&mut self, snapshot: TerrainDocument) {
        self.durable = Some(snapshot);
    }
    pub fn restore_saved(&mut self, snapshot: TerrainDocument) {
        self.end_stroke();
        self.replace(snapshot.clone());
        self.durable = Some(snapshot);
    }
    pub fn cancel(&mut self) {
        self.current = self.opening.clone();
        self.history.clear();
        self.stroke_start = None;
        self.changed();
    }
}
