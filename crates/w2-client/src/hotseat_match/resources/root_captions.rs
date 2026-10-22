//! Data-only original root captions. The optional executable is a bounded
//! byte source, never loaded or executed. No original caption text is embedded.
use crate::hotseat_match::controls::actor_draw::ActorStatus;
use w2_assets::{AssetError, AssetSource};

const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
const MAX_SELECTED_BYTES: usize = 16 * 1024;
const MAX_TEXT_BYTES: usize = 128;
const IMAGE_BASE: u32 = 0x400000;
//The original kill pointer array starts47f8dc; indices1..15 start here.
const KILL_POINTERS_ADDRESS: u32 = 0x47f8e0;
const MAX_ACTOR_NAME_BYTES: usize = 32;
//42cde0 copies each external pointed name to descriptor+21 (33-byte region
//before+44). This is physical1..48, NOT pointer order or a WEP row relation.
const STATUS_NAME_POINTERS: [u32; 48] = [
    0x47f818, 0x47f81c, 0x47f820, 0x47f8c8, 0x47f824, 0x47f828, 0x47f82c, 0x47f834, 0x47f83c,
    0x47f840, 0x47f844, 0x47f848, 0x47f84c, 0x47f850, 0x47f854, 0x47f88c, 0x47f858, 0x47f85c,
    0x47f8b0, 0x47f8c4, 0x47f870, 0x47f874, 0x47f878, 0x47f87c, 0x47f8cc, 0x47f884, 0x47f880,
    0x47f888, 0x47f894, 0x47f898, 0x47f8a4, 0x47f890, 0x47f8a8, 0x47f830, 0x47f8c0, 0x47f8ac,
    0x47f838, 0x47f860, 0x47f864, 0x47f868, 0x47f8b8, 0x47f8bc, 0x47f8b4, 0x47f86c, 0x47f8a0,
    0x47f89c, 0x47f8d0, 0x47f8d4,
];
// Selected table addresses and variant counts are lookup metadata. Kill counts
//1..15 use entries5..19; those mappings are not inferred from caption text.
const TABLES: [(u32, usize); 21] = [
    (0x47f4d0, 10),
    (0x47f500, 5),
    (0x47f518, 6),
    (0x47f538, 6),
    (0x47f388, 10),
    (0x47f558, 18),
    (0x47f5a8, 11),
    (0x47f5d8, 9),
    (0x47f600, 5),
    (0x47f618, 6),
    (0x47f638, 8),
    (0x47f660, 6),
    (0x47f680, 6),
    (0x47f6a0, 8),
    (0x47f6c8, 4),
    (0x47f6e0, 6),
    (0x47f700, 4),
    (0x47f718, 3),
    (0x47f728, 5),
    (0x47f740, 5),
    //41b9b1/413 uses its ALREADY selected1138 text_draw, then41a540.
    (0x47f3b8, 17),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum CaptionKind {
    Eliminated,
    Winner,
    Warning,
    SuddenDeath,
    Draw,
    Kills(u8),
    Activation,
}
impl CaptionKind {
    fn table(self) -> Result<usize, String> {
        match self {
            Self::Eliminated => Ok(0),
            Self::Winner => Ok(1),
            Self::Warning => Ok(2),
            Self::SuddenDeath => Ok(3),
            Self::Draw => Ok(4),
            Self::Activation => Ok(20),
            Self::Kills(count @ 1..=15) => Ok(4 + usize::from(count)),
            Self::Kills(_) => Err("Caption kill count must be in1..=15.".to_owned()),
        }
    }
    pub(in crate::hotseat_match) fn variant_count(self) -> Result<usize, String> {
        Ok(TABLES[self.table()?].1)
    }
    ///The producer has ALREADY consumed its one1138 draw, even when data is
    ///missing. These static counts keep selection independent of optional text.
    pub(in crate::hotseat_match) fn variant_index(self, draw: u32) -> Result<usize, String> {
        Ok(usize::from(draw as u8) % self.variant_count()?)
    }
}

#[derive(Clone, Debug, Default)]
pub(in crate::hotseat_match) struct CaptionCatalog {
    tables: Option<Vec<Vec<Vec<u8>>>>,
    actor_status: Option<ActorStatusCatalog>,
    pickup: Option<PickupCatalog>,
}

///4151a0's crate texts: weapon`%dx %s`, health`+%d`, and the special text
///its pointer selects. The weapon name is the same descriptor+21 name.
#[derive(Clone, Debug)]
struct PickupCatalog {
    weapon: Vec<u8>,
    health: Vec<u8>,
    special: Vec<u8>,
}

///41a540's external formats/units, not translated or embedded original text.
#[derive(Clone, Debug)]
struct ActorStatusCatalog {
    base: Vec<u8>,
    stock: Vec<u8>,
    fuse: Vec<u8>,
    bounce: Vec<u8>,
    quantity: Vec<u8>,
    low_bounce: Vec<u8>,
    high_bounce: Vec<u8>,
    fuse_unit: Vec<u8>,
    bounce_unit: Vec<u8>,
    quantity_prefix: Vec<u8>,
    names: Vec<Vec<u8>>,
}
impl CaptionCatalog {
    pub(in crate::hotseat_match) fn prepare(source: &dyn AssetSource) -> Result<Self, String> {
        let data = match source.read("worms2.exe") {
            Ok(data) => data,
            Err(AssetError::Missing { .. }) => return Ok(Self::default()),
            Err(error) => return Err(error.to_string()),
        };
        if data.bytes.len() > MAX_FILE_BYTES || data.info.bytes > MAX_FILE_BYTES as u64 {
            return Err("Original caption source exceeds16MiB.".to_owned());
        }
        if data.info.bytes != data.bytes.len() as u64
            || !data.info.path.eq_ignore_ascii_case("worms2.exe")
        {
            return Err("Original caption source identity or length changed.".to_owned());
        }
        Self::from_bytes(&data.bytes)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let image = Image::parse(bytes)?;
        let kill_pointers = image.range(KILL_POINTERS_ADDRESS, 15 * 4)?;
        let mut selected = selected_bytes(0, kill_pointers.len())?;
        for (index, (address, _)) in TABLES[5..20].iter().enumerate() {
            if dword(kill_pointers, index * 4)? != *address {
                return Err("Original caption kill-table mapping differs.".to_owned());
            }
        }
        let mut tables = Vec::with_capacity(TABLES.len());
        for (address, count) in TABLES {
            let pointers = image.range(address, (count + 1) * 4)?;
            selected = selected_bytes(selected, pointers.len())?;
            if dword(pointers, count * 4)? != 0 {
                return Err("Original caption table has no expected terminator.".to_owned());
            }
            let mut variants = Vec::with_capacity(count);
            for index in 0..count {
                let pointer = dword(pointers, index * 4)?;
                let window = image.tail(pointer, MAX_TEXT_BYTES + 1)?;
                let length = window
                    .iter()
                    .position(|byte| *byte == 0)
                    .ok_or("Original caption is missing its bounded NUL terminator.")?;
                selected = selected_bytes(selected, length + 1)?;
                let text = &window[..length];
                validate_format(text)?;
                variants.push(text.to_vec());
            }
            tables.push(variants);
        }
        let mut names = Vec::with_capacity(49);
        names.push(read_actor_name(&image, 0x4797cc, &mut selected)?);
        for address in STATUS_NAME_POINTERS {
            let pointer = dword(image.range(address, 4)?, 0)?;
            selected = selected_bytes(selected, 4)?;
            names.push(read_actor_name(&image, pointer, &mut selected)?);
        }
        //Validate exactly the same optional file in headless and desktop
        //builds. Only desktop presentation retains the validated text/name
        //buffers; headless keeps the public flush producer decision only.
        let base = read_status_format(&image, 0x478ac8, b"s", &mut selected)?;
        let stock = read_status_format(&image, 0x478ac0, b"d", &mut selected)?;
        let fuse = read_status_format(&image, 0x478ab8, b"ds", &mut selected)?;
        let bounce = read_status_format(&image, 0x478aa8, b"ss", &mut selected)?;
        let quantity = read_status_format(&image, 0x478a9c, b"sd", &mut selected)?;
        let low_bounce = read_status_text(&image, 0x478ab4, &mut selected)?;
        let high_bounce = read_status_text(&image, 0x478ab0, &mut selected)?;
        let fuse_unit = read_status_pointer(&image, 0x47f2e4, &mut selected)?;
        let bounce_unit = read_status_pointer(&image, 0x47f2dc, &mut selected)?;
        let quantity_prefix = read_status_pointer(&image, 0x47f2e0, &mut selected)?;
        let actor_status = ActorStatusCatalog {
            base,
            stock,
            fuse,
            bounce,
            quantity,
            low_bounce,
            high_bounce,
            fuse_unit,
            bounce_unit,
            quantity_prefix,
            names,
        };
        let pickup = PickupCatalog {
            weapon: read_status_format(&image, 0x4709e0, b"ds", &mut selected)?,
            health: read_status_format(&image, 0x4709dc, b"d", &mut selected)?,
            special: read_status_pointer(&image, 0x47f8d8, &mut selected)?,
        };
        Ok(Self {
            tables: Some(tables),
            actor_status: Some(actor_status),
            pickup: Some(pickup),
        })
    }

    ///The text4151a0 formats for one collected crate, before45cf70 posts it.
    pub(in crate::hotseat_match) fn format_pickup(
        &self,
        contents: w2_sim::world_objects::CratePickupNotice,
    ) -> Result<Option<Vec<u8>>, String> {
        use w2_sim::world_objects::CratePickupNotice;
        let Some(catalog) = &self.pickup else {
            return Ok(None);
        };
        let mut output = Vec::new();
        match contents {
            CratePickupNotice::Health(amount) => append_status_format(
                &mut output,
                &catalog.health,
                &[StatusArgument::Signed(i32::from(amount))],
            )?,
            CratePickupNotice::Weapon { physical, quantity } => {
                let Some(name) = u32::try_from(physical)
                    .ok()
                    .and_then(|physical| self.actor_status_name(physical))
                else {
                    return Ok(None);
                };
                let name = &name[..name
                    .iter()
                    .position(|&byte| byte == 0)
                    .unwrap_or(name.len())];
                append_status_format(
                    &mut output,
                    &catalog.weapon,
                    &[
                        StatusArgument::Signed(quantity as i32),
                        StatusArgument::Text(name),
                    ],
                )?
            }
            CratePickupNotice::Sentinel => output.extend_from_slice(&catalog.special),
        }
        Ok(Some(output))
    }

    ///Exact external name copied to the selected physical descriptor+21.
    ///Template copies retain their own overridden names; no metadata alias.
    pub(in crate::hotseat_match) fn actor_status_name(&self, physical: u32) -> Option<&[u8]> {
        self.actor_status
            .as_ref()?
            .names
            .get(usize::try_from(physical).ok()?)
            .map(Vec::as_slice)
    }

    ///The public baseformat controls42d's leading! flush. This decision is
    ///independent of per-view stock visibility and consumes no random draw.
    pub(in crate::hotseat_match) fn status_flush(&self) -> bool {
        self.actor_status
            .as_ref()
            .is_some_and(|catalog| catalog.base.first() == Some(&b'!'))
    }

    ///Format the frozen producer operands for ONE local view.41a540 appends
    ///the independent first/second/eighth classifier suffixes in this order.
    ///Only positive stock16c is subject to45bd70. Clip AFTER that projection,
    ///and strip one leading! exactly as the text42d recipient does.
    pub(in crate::hotseat_match) fn format_actor_status(
        &self,
        status: ActorStatus,
        weapon_name: &[u8],
        stock_visible: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        let Some(catalog) = &self.actor_status else {
            return Ok(None);
        };
        let length = weapon_name[..weapon_name.len().min(MAX_ACTOR_NAME_BYTES + 1)]
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(weapon_name.len());
        if length > MAX_ACTOR_NAME_BYTES {
            return Err("Actor status weapon name exceeds its32-byte descriptor bound.".to_owned());
        }
        let mut output = Vec::new();
        append_status_format(
            &mut output,
            &catalog.base,
            &[StatusArgument::Text(&weapon_name[..length])],
        )?;
        if let Some(stock) = status.stock_for_view(stock_visible) {
            append_status_format(
                &mut output,
                &catalog.stock,
                &[StatusArgument::Signed(stock)],
            )?;
        }
        if let Some(seconds) = status.fuse_seconds {
            append_status_format(
                &mut output,
                &catalog.fuse,
                &[
                    StatusArgument::Signed(seconds),
                    StatusArgument::Text(&catalog.fuse_unit),
                ],
            )?;
        }
        if let Some(high) = status.high_bounce {
            let value = if high {
                &catalog.high_bounce
            } else {
                &catalog.low_bounce
            };
            append_status_format(
                &mut output,
                &catalog.bounce,
                &[
                    StatusArgument::Text(value),
                    StatusArgument::Text(&catalog.bounce_unit),
                ],
            )?;
        }
        if let Some(quantity) = status.quantity {
            append_status_format(
                &mut output,
                &catalog.quantity,
                &[
                    StatusArgument::Text(&catalog.quantity_prefix),
                    StatusArgument::Signed(quantity),
                ],
            )?;
        }
        if output.first() == Some(&b'!') {
            output.remove(0);
        }
        output.truncate(80);
        Ok(Some(output))
    }

    ///Returns only bytes from the external data plus the supplied name. Names
    ///follow C-string termination; the128-byte host bound exceeds normal names.
    ///Leading! remains literal. The consuming root owns ring placement/clipping.
    pub(in crate::hotseat_match) fn format(
        &self,
        kind: CaptionKind,
        draw: u32,
        name: &[u8],
    ) -> Result<Option<Vec<u8>>, String> {
        let table = kind.table()?;
        let variant = kind.variant_index(draw)?;
        let Some(tables) = &self.tables else {
            return Ok(None);
        };
        let text = &tables[table][variant];
        let has_name = validate_format(text)?;
        let name = if has_name {
            let length = name[..name.len().min(MAX_TEXT_BYTES + 1)]
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(name.len());
            if length > MAX_TEXT_BYTES {
                return Err("Caption name exceeds its128-byte host bound.".to_owned());
            }
            &name[..length]
        } else {
            &[]
        };
        let mut output = Vec::with_capacity(text.len() + name.len());
        let mut cursor = 0;
        while cursor < text.len() {
            if text[cursor] == b'%' {
                if text[cursor + 1] == b's' {
                    output.extend_from_slice(name);
                } else {
                    output.push(b'%');
                }
                cursor += 2;
            } else {
                output.push(text[cursor]);
                cursor += 1;
            }
        }
        Ok(Some(output))
    }
}

fn read_actor_name(
    image: &Image<'_>,
    address: u32,
    selected: &mut usize,
) -> Result<Vec<u8>, String> {
    let window = image.tail(address, MAX_ACTOR_NAME_BYTES + 1)?;
    let length = window
        .iter()
        .position(|&byte| byte == 0)
        .ok_or("Actor status name exceeds its32-byte descriptor bound.")?;
    *selected = selected_bytes(*selected, length + 1)?;
    Ok(window[..length].to_vec())
}

fn read_status_text(
    image: &Image<'_>,
    address: u32,
    selected: &mut usize,
) -> Result<Vec<u8>, String> {
    let window = image.tail(address, MAX_TEXT_BYTES + 1)?;
    let length = window
        .iter()
        .position(|&byte| byte == 0)
        .ok_or("Actor status text has no bounded NUL terminator.")?;
    *selected = selected_bytes(*selected, length + 1)?;
    let text = &window[..length];
    if text.iter().any(|&byte| byte < 0x20 || byte == 0x7f) {
        return Err("Actor status text contains a nonliteral control byte.".to_owned());
    }
    Ok(text.to_vec())
}

fn read_status_pointer(
    image: &Image<'_>,
    address: u32,
    selected: &mut usize,
) -> Result<Vec<u8>, String> {
    let pointer = dword(image.range(address, 4)?, 0)?;
    *selected = selected_bytes(*selected, 4)?;
    read_status_text(image, pointer, selected)
}

fn read_status_format(
    image: &Image<'_>,
    address: u32,
    expected: &[u8],
    selected: &mut usize,
) -> Result<Vec<u8>, String> {
    let text = read_status_text(image, address, selected)?;
    let mut cursor = 0;
    let mut argument = 0;
    while cursor < text.len() {
        if text[cursor] == b'%' {
            cursor += 1;
            let specifier = *text
                .get(cursor)
                .ok_or("Actor status format ends with percent.")?;
            if specifier != b'%' {
                if expected.get(argument) != Some(&specifier) {
                    return Err(
                        "Actor status format does not match its original argument contract."
                            .to_owned(),
                    );
                }
                argument += 1;
            }
        }
        cursor += 1;
    }
    if argument != expected.len() {
        return Err("Actor status format omits an original argument.".to_owned());
    }
    Ok(text)
}

enum StatusArgument<'a> {
    Text(&'a [u8]),
    Signed(i32),
}

fn append_status_format(
    output: &mut Vec<u8>,
    format: &[u8],
    arguments: &[StatusArgument<'_>],
) -> Result<(), String> {
    let mut cursor = 0;
    let mut argument = 0;
    while cursor < format.len() {
        if format[cursor] != b'%' {
            output.push(format[cursor]);
        } else {
            cursor += 1;
            let specifier = *format
                .get(cursor)
                .ok_or("Actor status format ends with percent.")?;
            if specifier == b'%' {
                output.push(b'%');
            } else {
                match (specifier, arguments.get(argument)) {
                    (b's', Some(StatusArgument::Text(bytes))) => output.extend_from_slice(bytes),
                    (b'd', Some(StatusArgument::Signed(value))) => {
                        output.extend_from_slice(value.to_string().as_bytes())
                    }
                    _ => {
                        return Err(
                            "Actor status formatting argument differs from its contract."
                                .to_owned(),
                        );
                    }
                }
                argument += 1;
            }
        }
        cursor += 1;
    }
    if argument != arguments.len() {
        return Err("Actor status formatting did not consume its arguments.".to_owned());
    }
    Ok(())
}

fn selected_bytes(current: usize, extra: usize) -> Result<usize, String> {
    current
        .checked_add(extra)
        .filter(|value| *value <= MAX_SELECTED_BYTES)
        .ok_or_else(|| "Original caption selection exceeds16KiB.".to_owned())
}
fn validate_format(text: &[u8]) -> Result<bool, String> {
    let mut name = false;
    let mut cursor = 0;
    while cursor < text.len() {
        let byte = text[cursor];
        if byte < 0x20 || byte == 0x7f {
            return Err("Original caption contains a nonliteral control byte.".to_owned());
        }
        if byte == b'%' {
            match text.get(cursor + 1) {
                Some(b'%') => {}
                Some(b's') if !name => name = true,
                _ => return Err("Unsupported original caption format.".to_owned()),
            }
            cursor += 2;
        } else {
            cursor += 1;
        }
    }
    Ok(name)
}

#[derive(Clone, Copy)]
struct Section {
    rva: u32,
    offset: usize,
    size: usize,
}
struct Image<'a> {
    bytes: &'a [u8],
    sections: Vec<Section>,
}
impl<'a> Image<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        if bytes.len() > MAX_FILE_BYTES || bytes.get(..2) != Some(b"MZ") {
            return Err("Original captions require a bounded PE32 x86 data file.".to_owned());
        }
        let nt =
            usize::try_from(dword(bytes, 0x3c)?).map_err(|_| "Caption PE offset overflows.")?;
        if region(bytes, nt, 4)? != b"PE\0\0" || word(bytes, add(nt, 4)?)? != 0x14c {
            return Err("Original captions require PE32 x86 sections.".to_owned());
        }
        let count = usize::from(word(bytes, add(nt, 6)?)?);
        let optional_size = usize::from(word(bytes, add(nt, 20)?)?);
        if !(1..=96).contains(&count) || optional_size < 96 {
            return Err("Unsupported original caption PE headers.".to_owned());
        }
        let optional_at = add(nt, 24)?;
        let optional = region(bytes, optional_at, optional_size)?;
        if word(optional, 0)? != 0x10b || dword(optional, 28)? != IMAGE_BASE {
            return Err("Original caption image base or PE32 profile differs.".to_owned());
        }
        let table = add(optional_at, optional_size)?;
        region(bytes, table, count * 40)?;
        let headers =
            usize::try_from(dword(optional, 60)?).map_err(|_| "Caption header size overflows.")?;
        if headers < add(table, count * 40)? || headers > bytes.len() {
            return Err("Original caption section headers are truncated.".to_owned());
        }
        let image_size = dword(optional, 56)?;
        if u64::from(image_size) < headers as u64
            || u64::from(IMAGE_BASE) + u64::from(image_size) > u64::from(u32::MAX) + 1
        {
            return Err("Original caption image size is invalid.".to_owned());
        }
        let mut sections: Vec<Section> = Vec::with_capacity(count);
        for index in 0..count {
            let at = add(table, index * 40)?;
            let rva = dword(bytes, add(at, 12)?)?;
            let size = usize::try_from(dword(bytes, add(at, 16)?)?)
                .map_err(|_| "Caption section size overflows.")?;
            let offset = usize::try_from(dword(bytes, add(at, 20)?)?)
                .map_err(|_| "Caption section offset overflows.")?;
            if size == 0 {
                continue;
            }
            if offset < headers || u64::from(rva) + size as u64 > u64::from(image_size) {
                return Err("Original caption section range overflows its profile.".to_owned());
            }
            region(bytes, offset, size)?;
            for prior in &sections {
                if overlaps(u64::from(rva), size, u64::from(prior.rva), prior.size)
                    || overlaps(offset as u64, size, prior.offset as u64, prior.size)
                {
                    return Err("Ambiguous original caption section mapping.".to_owned());
                }
            }
            sections.push(Section { rva, offset, size });
        }
        Ok(Self { bytes, sections })
    }
    fn tail(&self, address: u32, maximum: usize) -> Result<&'a [u8], String> {
        let rva = address
            .checked_sub(IMAGE_BASE)
            .ok_or("Caption pointer precedes its image.")?;
        for section in &self.sections {
            if let Some(delta) = rva.checked_sub(section.rva)
                && (delta as usize) < section.size
            {
                let delta = delta as usize;
                return region(
                    self.bytes,
                    add(section.offset, delta)?,
                    maximum.min(section.size - delta),
                );
            }
        }
        Err("Caption pointer has no file-backed section.".to_owned())
    }
    fn range(&self, address: u32, length: usize) -> Result<&'a [u8], String> {
        let bytes = self.tail(address, length)?;
        if bytes.len() != length {
            return Err("Caption range crosses a file-backed section.".to_owned());
        }
        Ok(bytes)
    }
}
fn overlaps(a: u64, an: usize, b: u64, bn: usize) -> bool {
    a < b + bn as u64 && b < a + an as u64
}
fn add(a: usize, b: usize) -> Result<usize, String> {
    a.checked_add(b)
        .ok_or_else(|| "Original caption offset overflows.".to_owned())
}
fn region(bytes: &[u8], offset: usize, length: usize) -> Result<&[u8], String> {
    bytes
        .get(offset..add(offset, length)?)
        .ok_or_else(|| "Original caption data is truncated.".to_owned())
}
fn word(bytes: &[u8], offset: usize) -> Result<u16, String> {
    Ok(u16::from_le_bytes(
        region(bytes, offset, 2)?
            .try_into()
            .map_err(|_| "Caption word is truncated.")?,
    ))
}
fn dword(bytes: &[u8], offset: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(
        region(bytes, offset, 4)?
            .try_into()
            .map_err(|_| "Caption DWORD is truncated.")?,
    ))
}

#[cfg(test)]
mod pickup_tests {
    use super::*;
    use w2_sim::world_objects::CratePickupNotice;

    #[test]
    fn no_original_executable_gives_no_pickup_text() {
        let catalog = CaptionCatalog::default();
        assert_eq!(
            catalog.format_pickup(CratePickupNotice::Health(25)),
            Ok(None)
        );
    }

    #[test]
    #[ignore = "needs an original install in W2_MENU_ART_ROOT"]
    fn pickups_use_the_original_crate_texts() {
        let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
        let source = w2_assets::NativeDirectory::open(root).unwrap();
        let catalog = CaptionCatalog::prepare(&source).unwrap();
        let text = |notice| String::from_utf8(catalog.format_pickup(notice).unwrap().unwrap());
        assert_eq!(text(CratePickupNotice::Health(25)).unwrap(), "+25");
        assert_eq!(
            text(CratePickupNotice::Weapon {
                physical: 1,
                quantity: 2
            })
            .unwrap(),
            "2x Bazooka"
        );
        assert_eq!(text(CratePickupNotice::Sentinel).unwrap(), "???????");
    }
}
