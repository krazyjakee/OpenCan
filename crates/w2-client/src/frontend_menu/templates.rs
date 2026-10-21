//! Selected dialog data through the existing frontend resource/cache owner.
//! Template units and font declarations are data, not measured native metrics.
use super::*;
use std::collections::BTreeMap;

pub(super) const RECORD: u16 = 0x7ffd;
const MAX_BYTES: usize = 128 * 1024;
const MAX_TEMPLATE_BYTES: usize = 8192;
// Dialog154 declares75 controls/4872bytes. Keep the imported profile bounded.
const MAX_CONTROLS: u16 = 128;
pub(crate) const LAYOUT_DIALOGS: [u16; 23] = [
    102, 154, 155, 194, 195, 198, 203, 205, 206, 207, 208, 209, 221, 222, 243, 245, 246, 295, 297,
    302, 327, 402, 4938,
];
pub(super) const TERRAIN_DIALOGS: [u16; 5] = [139, 140, 143, 145, 288];
pub(super) const SETUP_TEAM_DIALOGS: [u16; 3] = [149, 131, 152];
pub(super) const MISSION_DIALOGS: [u16; 4] = [2141, 2142, 2144, 2145];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogRect {
    pub x: i16,
    pub y: i16,
    pub width: i16,
    pub height: i16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogFont {
    pub point_size: u16,
    pub typeface: String,
    /// Standard templates do not declare these extended font attributes.
    pub weight: Option<u16>,
    pub italic: Option<u8>,
    pub charset: Option<u8>,
}

/// Ordered resource control, including anonymous statics and native styles.
/// The ID lookup remains available separately for existing behaviour owners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogControl {
    pub id: u32,
    pub bounds: DialogRect,
    pub style: u32,
    pub extended_style: u32,
    pub class: DialogClass,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogClass {
    Ordinal(u16),
    Name(String),
    None,
}

impl DialogControl {
    pub fn is_button(&self) -> bool {
        matches!(&self.class, DialogClass::Ordinal(0x80))
            || matches!(&self.class, DialogClass::Name(name) if name.eq_ignore_ascii_case("BUTTON"))
    }
    pub fn visible(&self) -> bool {
        self.style & 0x1000_0000 != 0
    }
    pub fn enabled(&self) -> bool {
        self.style & 0x0800_0000 == 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogTemplate {
    pub title: String,
    pub bounds: DialogRect,
    pub font: Option<DialogFont>,
    pub controls: BTreeMap<u32, DialogRect>,
    pub ordered_controls: Vec<DialogControl>,
    /// Literal UTF-16 resource labels, independent of canonical control IDs.
    pub control_text: BTreeMap<u32, String>,
    /// Automatic BUTTON checkbox state counts from the supplied class/style.
    /// Other classes and manual checkbox handlers are not inferred.
    pub automatic_check_states: BTreeMap<u32, u8>,
}

impl DialogTemplate {
    pub const MAX_BYTES: usize = MAX_TEMPLATE_BYTES;

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        parse(bytes)
    }

    pub fn default_button(&self) -> Option<u32> {
        self.ordered_controls
            .iter()
            .find(|control| {
                control.is_button()
                    && control.visible()
                    && control.enabled()
                    && control.style & 0xf == 1
            })
            .map(|control| control.id)
    }
    pub fn cancel_button(&self) -> Option<u32> {
        self.ordered_controls
            .iter()
            .find(|control| {
                control.id == 2 && control.is_button() && control.visible() && control.enabled()
            })
            .map(|control| control.id)
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl Cursor<'_> {
    fn word(&mut self) -> Result<u16, String> {
        let value = word(self.bytes, self.at)?;
        self.at += 2;
        Ok(value)
    }
    fn dword(&mut self) -> Result<u32, String> {
        let value = dword(self.bytes, self.at)?;
        self.at += 4;
        Ok(value)
    }
    fn byte(&mut self) -> Result<u8, String> {
        let value = region(self.bytes, self.at, 1)?[0];
        self.at += 1;
        Ok(value)
    }
    fn align(&mut self) {
        self.at = (self.at + 3) & !3;
    }
    fn string(&mut self, first: u16) -> Result<String, String> {
        let mut units = Vec::new();
        let mut next = first;
        while next != 0 {
            if units.len() == 128 {
                return Err("Frontend dialog text exceeds its bound.".to_owned());
            }
            units.push(next);
            next = self.word()?;
        }
        String::from_utf16(&units).map_err(|_| "Frontend dialog text has invalid UTF16.".to_owned())
    }
    fn identifier(&mut self) -> Result<(), String> {
        match self.word()? {
            0 => {}
            0xffff => {
                self.word()?;
            }
            first => {
                self.string(first)?;
            }
        }
        Ok(())
    }
    fn text_identifier(&mut self) -> Result<Option<String>, String> {
        match self.word()? {
            0xffff => {
                self.word()?;
                Ok(None)
            }
            first => self.string(first).map(Some),
        }
    }
    fn control_class(&mut self) -> Result<DialogClass, String> {
        match self.word()? {
            0 => Ok(DialogClass::None),
            0xffff => self.word().map(DialogClass::Ordinal),
            first => self.string(first).map(DialogClass::Name),
        }
    }
    fn rect(&mut self) -> Result<DialogRect, String> {
        let rect = DialogRect {
            x: self.word()? as i16,
            y: self.word()? as i16,
            width: self.word()? as i16,
            height: self.word()? as i16,
        };
        if !(0..=8192).contains(&rect.width) || !(0..=8192).contains(&rect.height) {
            return Err(
                "Frontend dialog size is outside the supported template profile.".to_owned(),
            );
        }
        Ok(rect)
    }
}

fn parse(bytes: &[u8]) -> Result<DialogTemplate, String> {
    if bytes.len() > MAX_TEMPLATE_BYTES {
        return Err("Frontend dialog exceeds its import bound.".to_owned());
    }
    let extended = word(bytes, 2)? == 0xffff;
    let mut cursor = Cursor { bytes, at: 0 };
    let style = if extended {
        if cursor.word()? != 1 || cursor.word()? != 0xffff {
            return Err("Unsupported extended frontend dialog.".to_owned());
        }
        cursor.dword()?;
        cursor.dword()?;
        cursor.dword()?
    } else {
        let style = cursor.dword()?;
        cursor.dword()?;
        style
    };
    let count = cursor.word()?;
    if count > MAX_CONTROLS {
        return Err("Frontend dialog has too many controls.".to_owned());
    }
    let bounds = cursor.rect()?;
    cursor.identifier()?;
    cursor.identifier()?;
    let first = cursor.word()?;
    let title = cursor.string(first)?;
    let font = if style & 0x40 != 0 {
        let point_size = cursor.word()?;
        if !(1..=72).contains(&point_size) {
            return Err("Unsupported frontend template font size.".to_owned());
        }
        let (weight, italic, charset) = if extended {
            let weight = cursor.word()?;
            let italic = cursor.byte()?;
            let charset = cursor.byte()?;
            if weight > 1000 || italic > 1 {
                return Err("Unsupported frontend template font attributes.".to_owned());
            }
            (Some(weight), Some(italic), Some(charset))
        } else {
            (None, None, None)
        };
        let first = cursor.word()?;
        let typeface = cursor.string(first)?;
        if typeface.is_empty() {
            return Err("Frontend template font has no family.".to_owned());
        }
        Some(DialogFont {
            point_size,
            typeface,
            weight,
            italic,
            charset,
        })
    } else {
        None
    };
    let mut controls = BTreeMap::new();
    let mut control_text = BTreeMap::new();
    let mut automatic_check_states = BTreeMap::new();
    let mut ordered_controls = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        cursor.align();
        if extended {
            cursor.dword()?;
        }
        let first_style = cursor.dword()?;
        let second_style = cursor.dword()?;
        let control_style = if extended { second_style } else { first_style };
        let extended_style = if extended { first_style } else { second_style };
        let rect = cursor.rect()?;
        let id = if extended {
            cursor.dword()?
        } else {
            u32::from(cursor.word()?)
        };
        let class = cursor.control_class()?;
        let text = cursor.text_identifier()?;
        // The selected supplied templates have no creation payload. Diagnose
        // another profile rather than accepting native object initialization.
        if cursor.word()? != 0 {
            return Err("Unsupported frontend dialog creation data.".to_owned());
        }
        if id != u32::MAX && id != 0xffff && controls.insert(id, rect).is_some() {
            return Err("Frontend dialog contains a duplicate control ID.".to_owned());
        }
        if id != u32::MAX
            && id != 0xffff
            && let Some(text) = text
        {
            control_text.insert(id, text);
        }
        let control = DialogControl {
            id,
            bounds: rect,
            style: control_style,
            extended_style,
            class,
        };
        let button = control.is_button();
        ordered_controls.push(control);
        if id != u32::MAX && id != 0xffff && button {
            match control_style & 0xf {
                3 => {
                    automatic_check_states.insert(id, 2);
                }
                6 => {
                    automatic_check_states.insert(id, 3);
                }
                _ => {}
            }
        }
    }
    //The pinned208 resource has a final zero WORD after its declared items
    //(344 consumed bytes,346 resource bytes). Admit only that bounded null
    //tail, not arbitrary creation data or additional control records.
    if cursor.at != bytes.len() && !(bytes.len() == cursor.at + 2 && bytes[cursor.at..] == [0, 0]) {
        return Err("Unexpected trailing frontend dialog data.".to_owned());
    }
    Ok(DialogTemplate {
        title,
        bounds,
        font,
        controls,
        control_text,
        automatic_check_states,
        ordered_controls,
    })
}

fn ids() -> impl Iterator<Item = u16> {
    std::iter::once(200).chain(4900..=4937)
}

fn validate_page(id: u16, template: &DialogTemplate) -> Result<(), String> {
    if id == 200 {
        return Ok(());
    }
    for control in w2_formats::weapon_scheme::weapon_controls() {
        let get = |id: u16| template.controls.get(&u32::from(id));
        let Some(label) = get(control.base_id) else {
            if get(control.input_id).is_some() || get(control.base_id + 2).is_some() {
                return Err(
                    "Original weapon template contains an input without its field label."
                        .to_owned(),
                );
            }
            continue;
        };
        let input =
            get(control.input_id).ok_or("Original weapon template is missing a field input.")?;
        let checkbox = control.editor_range.is_none();
        if (label.y == input.y) != checkbox
            || label.width <= 0
            || label.height <= 0
            || input.width <= 0
            || input.height <= 0
        {
            return Err(
                "Original weapon template has an unsupported control arrangement.".to_owned(),
            );
        }
        if !checkbox {
            let readout = get(control.base_id + 2)
                .ok_or("Original weapon template is missing a field readout.")?;
            if readout.width <= 0 || readout.height <= 0 {
                return Err("Original weapon template has an unsupported readout size.".to_owned());
            }
        }
    }
    Ok(())
}

pub(super) fn decode(bytes: &[u8]) -> Result<BTreeMap<u16, DialogTemplate>, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Frontend template group exceeds its bound.".to_owned());
    }
    let mut cursor = 0;
    let mut result = BTreeMap::new();
    for id in ids() {
        if word(bytes, cursor)? != id {
            return Err("Frontend templates are incomplete, duplicate or unordered.".to_owned());
        }
        let length = dword(bytes, cursor + 2)? as usize;
        let template = parse(region(bytes, cursor + 6, length)?)?;
        validate_page(id, &template)?;
        result.insert(id, template);
        cursor += 6 + length;
    }
    //Older data-only imports end after the39 original scheme templates.
    //The optional mission suffix is complete and ordered when present.
    if cursor < bytes.len() && word(bytes, cursor)? == MISSION_DIALOGS[0] {
        for id in MISSION_DIALOGS {
            if word(bytes, cursor)? != id {
                return Err("Mission templates are incomplete, duplicate or unordered.".to_owned());
            }
            let length = dword(bytes, cursor + 2)? as usize;
            result.insert(id, parse(region(bytes, cursor + 6, length)?)?);
            cursor += 6 + length;
        }
    }
    if cursor < bytes.len() && word(bytes, cursor)? == LAYOUT_DIALOGS[0] {
        for id in LAYOUT_DIALOGS {
            if word(bytes, cursor)? != id {
                return Err(
                    "Frontend layout templates are incomplete, duplicate or unordered.".to_owned(),
                );
            }
            let length = dword(bytes, cursor + 2)? as usize;
            result.insert(id, parse(region(bytes, cursor + 6, length)?)?);
            cursor += 6 + length;
        }
    }
    //An optional final family upgrades66-template imports without rewriting
    //the39/43 legacy prefix or the complete23-dialog layout suffix.
    if cursor < bytes.len() && word(bytes, cursor)? == TERRAIN_DIALOGS[0] {
        for id in TERRAIN_DIALOGS {
            if word(bytes, cursor)? != id {
                return Err("Terrain templates are incomplete, duplicate or unordered.".to_owned());
            }
            let length = dword(bytes, cursor + 2)? as usize;
            result.insert(id, parse(region(bytes, cursor + 6, length)?)?);
            cursor += 6 + length;
        }
    }
    if cursor < bytes.len() && word(bytes, cursor)? == SETUP_TEAM_DIALOGS[0] {
        for id in SETUP_TEAM_DIALOGS {
            if word(bytes, cursor)? != id {
                return Err(
                    "Setup/team templates are incomplete, duplicate or unordered.".to_owned(),
                );
            }
            let length = dword(bytes, cursor + 2)? as usize;
            result.insert(id, parse(region(bytes, cursor + 6, length)?)?);
            cursor += 6 + length;
        }
    }
    if cursor != bytes.len() {
        return Err("Unexpected trailing frontend template group.".to_owned());
    }
    Ok(result)
}

pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    if resources.dialog(200)?.is_none() {
        // An absent optional group is supported, but the parent cannot hide
        // a partially supplied page group and silently discard accepted data.
        for id in (4900..=4937)
            .chain(MISSION_DIALOGS)
            .chain(LAYOUT_DIALOGS)
            .chain(TERRAIN_DIALOGS)
            .chain(SETUP_TEAM_DIALOGS)
        {
            if resources.dialog(id)?.is_some() {
                return Err("Original frontend template group is incomplete.".to_owned());
            }
        }
        return Ok(());
    }
    let mut bytes = Vec::new();
    for id in ids() {
        let template = resources
            .dialog(id)?
            .ok_or("Original frontend template group is incomplete.")?;
        validate_page(id, &parse(template)?)?;
        if bytes.len() + 6 + template.len() > MAX_BYTES {
            return Err("Frontend template group exceeds its import bound.".to_owned());
        }
        bytes.extend_from_slice(&id.to_le_bytes());
        bytes.extend_from_slice(&(template.len() as u32).to_le_bytes());
        bytes.extend_from_slice(template);
    }
    let missions = MISSION_DIALOGS
        .map(|id| resources.dialog(id))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    if missions.iter().any(Option::is_some) {
        for (id, template) in MISSION_DIALOGS.into_iter().zip(missions) {
            let template = template.ok_or("Original mission template group is incomplete.")?;
            parse(template)?;
            if bytes.len() + 6 + template.len() > MAX_BYTES {
                return Err("Mission templates exceed their import bound.".to_owned());
            }
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&(template.len() as u32).to_le_bytes());
            bytes.extend_from_slice(template);
        }
    }
    let layouts = LAYOUT_DIALOGS
        .map(|id| resources.dialog(id))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    if layouts.iter().any(Option::is_some) {
        for (id, template) in LAYOUT_DIALOGS.into_iter().zip(layouts) {
            let template =
                template.ok_or("Original frontend layout template group is incomplete.")?;
            parse(template)?;
            if bytes.len() + 6 + template.len() > MAX_BYTES {
                return Err("Frontend layout templates exceed their import bound.".to_owned());
            }
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&(template.len() as u32).to_le_bytes());
            bytes.extend_from_slice(template);
        }
    }
    let terrain = TERRAIN_DIALOGS
        .map(|id| resources.dialog(id))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    if terrain.iter().any(Option::is_some) {
        for (id, template) in TERRAIN_DIALOGS.into_iter().zip(terrain) {
            let template = template.ok_or("Original terrain template group is incomplete.")?;
            parse(template)?;
            if bytes.len() + 6 + template.len() > MAX_BYTES {
                return Err("Terrain templates exceed their import bound.".to_owned());
            }
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&(template.len() as u32).to_le_bytes());
            bytes.extend_from_slice(template);
        }
    }
    let setup_team = SETUP_TEAM_DIALOGS
        .map(|id| resources.dialog(id))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    if setup_team.iter().any(Option::is_some) {
        for (id, template) in SETUP_TEAM_DIALOGS.into_iter().zip(setup_team) {
            let template = template.ok_or("Original setup/team template group is incomplete.")?;
            parse(template)?;
            if bytes.len() + 6 + template.len() > MAX_BYTES {
                return Err("Setup/team templates exceed their import bound.".to_owned());
            }
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&(template.len() as u32).to_le_bytes());
            bytes.extend_from_slice(template);
        }
    }
    if bundle.len() + 6 + bytes.len() > MAX_BUNDLE_BYTES {
        return Err("Original frontend resources exceed the bounded import.".to_owned());
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    bundle.extend_from_slice(&bytes);
    Ok(())
}
