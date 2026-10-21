//! Selected scene color identity, prepared with the existing IMG reader.
//! `43e2a0` maps compact pixel1 to palette triplet0 through exact RGB interning.
//! Reserved/global indices remain explicit rather than acquiring guessed RGB.

use w2_formats::image::{ImageDepth, ImageRecord};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScenePixelColor {
    Rgb([u8; 3]),
    GlobalIndex(u8),
}

impl ScenePixelColor {
    ///The caller supplies the original registration owner. Equal RGBs in
    ///different groups must not be looked up across the complete device table.
    pub(super) fn palette_group(
        self,
        prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
        source_group: usize,
    ) -> Result<Option<super::palette_pixels::PaletteGroup>, String> {
        let slot = match self {
            Self::GlobalIndex(slot) => slot,
            Self::Rgb(rgb) => {
                let Some(prefix) = prefix else {
                    return Ok(None);
                };
                prefix.mapping(source_group, &rgb)?[0]
            }
        };
        Ok(Some(super::palette_pixels::PaletteGroup::from_device_slot(
            slot,
        )))
    }

    pub(super) fn rgb_with(
        self,
        prefix: Option<&super::palette_prefix::DevicePalettePrefix>,
    ) -> Result<[u8; 3], String> {
        if let Self::GlobalIndex(index) = self
            && let Some(rgb) = prefix.and_then(|prefix| prefix.color(index))
        {
            return Ok(rgb);
        }
        self.rgb()
    }

    pub(super) fn rgb(self) -> Result<[u8; 3], String> {
        match self {
            Self::Rgb(rgb) => Ok(rgb),
            //Complete40b280/query098 clears all256 device entries at+44
            //before creating its palette. Source registries exclude0 and
            //40c640 only uploads registered slots. Thus opaque global0 is
            //black; source-color-key handling remains a separate operation.
            Self::GlobalIndex(0) => Ok([0; 3]),
            Self::GlobalIndex(index) => Err(format!(
                "Selected theme uses unresolved global color index{index}; no RGB substitute was installed."
            )),
        }
    }
}

#[derive(Clone)]
pub(super) struct SceneColors {
    pub(super) fill: ScenePixelColor,
    pub(super) gradient: Vec<ScenePixelColor>,
}

impl SceneColors {
    ///Complete448bb0 stores exact interned RGB(0,0,0) at shared3108,
    ///which the complete45bf40 getter exposes as shared index8.
    pub(super) const OUTSIDE: ScenePixelColor = ScenePixelColor::Rgb([0, 0, 0]);

    pub(super) fn prepare(
        fill: &ImageRecord<'_>,
        gradient: &ImageRecord<'_>,
    ) -> Result<Self, String> {
        let fill = pixel(fill, 0, 0)?;
        //45aa10 scans the first column in row order, stopping as soon as20
        //distinct converted colors exist. It does not enumerate the palette
        //or collapse the reserved zero index into an interned black entry.
        let mut colors = Vec::with_capacity(20);
        for y in 0..gradient.height {
            if colors.len() == 20 {
                break;
            }
            let color = pixel(gradient, 0, y)?;
            if !colors.contains(&color) {
                colors.push(color);
            }
        }
        if colors.is_empty() {
            return Err("The selected gradient has no first-column color.".to_owned());
        }
        Ok(Self {
            fill,
            gradient: colors,
        })
    }
}

pub(super) fn pixel(image: &ImageRecord<'_>, x: u16, y: u16) -> Result<ScenePixelColor, String> {
    if image.depth != ImageDepth::Indexed8 {
        return Err("Scene color preparation requires an indexed IMG.".to_owned());
    }
    let index = image
        .index_at(x, y)
        .ok_or("Scene color pixel is outside the selected IMG.")?;
    index_color(image, index)
}

pub(super) fn index_color(image: &ImageRecord<'_>, index: u8) -> Result<ScenePixelColor, String> {
    let Some(palette) = image.palette.as_ref() else {
        return Ok(ScenePixelColor::GlobalIndex(index));
    };
    if index == 0 {
        return Ok(ScenePixelColor::GlobalIndex(0));
    }
    palette
        .rgb_at(usize::from(index) - 1)
        .map(ScenePixelColor::Rgb)
        .ok_or_else(|| format!("Scene IMG stored index{index} exceeds its compact palette."))
}
