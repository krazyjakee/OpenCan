//! Exact42c830 table construction, reused from cached query400 and the saved
//! archive census. These are distinct source images, not generated rotations.
use w2_formats::archive::Directory;
use w2_formats::image::ImageRecord;
use w2_sim::terrain_tools::GirderVariant;

const NAMES: [&str; 18] = [
    r"data\img\grds0.img",
    r"data\img\grds1.img",
    r"data\img\grds2.img",
    r"data\img\grds3.img",
    r"data\img\grds4.img",
    r"data\img\grds5.img",
    r"data\img\grds6.img",
    r"data\img\grds7.img",
    r"data\img\grds8.img",
    r"data\img\grdl0.img",
    r"data\img\grdl1.img",
    r"data\img\grdl2.img",
    r"data\img\grdl3.img",
    r"data\img\grdl4.img",
    r"data\img\grdl5.img",
    r"data\img\grdl6.img",
    r"data\img\grdl7.img",
    r"data\img\grdl8.img",
];

#[derive(Clone, Debug)]
pub(in crate::hotseat_match) struct PreparedGirderImage {
    bytes: Vec<u8>,
    size: [i32; 2],
    indices: Option<Vec<u8>>,
}
impl PreparedGirderImage {
    pub fn size(&self) -> [i32; 2] {
        self.size
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn indices(&self) -> Result<&[u8], String> {
        self.indices
            .as_deref()
            .ok_or_else(|| "The Girder image palette is not bound to this match.".to_owned())
    }
    ///Raw checked pixels/palette, retained without display conversion. The two
    ///original virtual3c writes must use their actual destination operators.
    pub fn image(&self) -> ImageRecord<'_> {
        ImageRecord::parse(&self.bytes).expect("checked retained Girder image")
    }
}

#[derive(Clone, Debug)]
pub(in crate::hotseat_match) struct PreparedGirderBank {
    images: [PreparedGirderImage; 18],
}
impl PreparedGirderBank {
    pub fn prepare(directory: &Directory<'_>) -> Result<Self, String> {
        Self::prepare_with(|name| directory.get(name).map(|entry| entry.data))
    }

    fn prepare_with<'image>(
        mut lookup: impl FnMut(&str) -> Option<&'image [u8]>,
    ) -> Result<Self, String> {
        let mut images: [Option<PreparedGirderImage>; 18] = core::array::from_fn(|_| None);
        let mut bytes = 0usize;
        for cell in 0..9 {
            //Original reads small(i), large(i) before advancing i; the table
            //stores small at1b8+4i and large at1d8+4(i+1), without aliasing.
            for index in [cell, cell + 9] {
                let name = NAMES[index];
                let source =
                    lookup(name).ok_or_else(|| format!("The sprite archive is missing {name}."))?;
                bytes = bytes
                    .checked_add(source.len())
                    .ok_or("Girder image size overflow.")?;
                if bytes > crate::source::SHELL_READ_BYTES {
                    return Err("Girder images exceed the supported byte limit.".to_owned());
                }
                let image = ImageRecord::parse(source)
                    .map_err(|error| format!("Invalid Girder image {name}: {error}"))?;
                images[index] = Some(PreparedGirderImage {
                    bytes: source.to_vec(),
                    size: [i32::from(image.width), i32::from(image.height)],
                    indices: None,
                });
            }
        }
        Ok(Self {
            images: images.map(|image| image.expect("all18checked Girder cells prepared")),
        })
    }

    pub const fn len(&self) -> usize {
        18
    }

    ///43e2a0 registers each compact RGB in the existing context, remaps the
    ///checked indexed pixels and preserves transparent zero. A palette-less
    ///source refers to that context, never to RGBA alpha or invented colours.
    pub fn bind_palette(
        &mut self,
        palette: &mut w2_formats::palette_registry::PaletteRegistry,
    ) -> Result<(), String> {
        let mut staged_palette = palette.clone();
        let mut indices: [Option<Vec<u8>>; 18] = core::array::from_fn(|_| None);
        for cell in 0..9 {
            for index in [cell, cell + 9] {
                let image = self.images[index].image();
                if image.depth != w2_formats::image::ImageDepth::Indexed8 {
                    return Err("Girder requires the recovered indexed8 source images.".to_owned());
                }
                let map = image
                    .palette
                    .as_ref()
                    .map(|source| {
                        source
                            .rgb_triplets
                            .as_chunks::<3>()
                            .0
                            .iter()
                            .map(|rgb| {
                                staged_palette.register(rgb.map(u16::from)).ok_or(
                                    "Girder images exceed the checked terrain palette.".to_owned(),
                                )
                            })
                            .collect::<Result<Vec<_>, String>>()
                    })
                    .transpose()?;
                let mut rows =
                    Vec::with_capacity(usize::from(image.width) * usize::from(image.height));
                for y in 0..image.height {
                    for x in 0..image.width {
                        let value = image
                            .index_at(x, y)
                            .ok_or("Girder source pixel is unavailable.")?;
                        rows.push(if value == 0 {
                            0
                        } else if let Some(map) = &map {
                            *map.get(usize::from(value) - 1)
                                .ok_or("Girder compact palette index is invalid.")?
                        } else if staged_palette.slot_rgb(value).is_some() {
                            value
                        } else {
                            return Err(
                                "Girder source refers to an unavailable terrain colour.".to_owned()
                            );
                        });
                    }
                }
                indices[index] = Some(rows);
            }
        }
        for (image, rows) in self.images.iter_mut().zip(indices) {
            image.indices = rows;
        }
        *palette = staged_palette;
        Ok(())
    }

    pub fn image(&self, variant: GirderVariant) -> Result<&PreparedGirderImage, String> {
        self.images
            .get(variant.index())
            .ok_or_else(|| "The selected Girder image is unavailable.".to_owned())
    }
}
