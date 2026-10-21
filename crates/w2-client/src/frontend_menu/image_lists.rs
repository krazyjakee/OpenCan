//! Original41fda0 image-list construction over admitted external artwork.
//! Cell descriptors borrow uploaded strips; no duplicated pixel atlases or
//! executable resources are loaded by normal presentation.
use super::MenuImage;

pub(crate) const NATION_STRIPS: [u16; 52] = [
    393, 342, 392, 354, 365, 376, 386, 389, 390, 391, 343, 344, 345, 346, 347, 348, 349, 350, 351,
    352, 353, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 366, 367, 368, 369, 370, 371, 372,
    373, 374, 375, 377, 378, 379, 380, 381, 382, 383, 384, 385, 387, 388,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum List {
    Small,
    Large,
    Nations,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub bitmap: u16,
    pub x: u16,
    pub width: u16,
    pub height: u16,
    pub strip_width: u16,
}

/// Three CImageList objects:576bd4=22x18,576bcc=44x18,576bc0=44x36.
/// The neighbouring576bc8 is the selected Nation value, not a list field.
#[derive(Default)]
pub(crate) struct ImageLists {
    small: Vec<Cell>,
    large: Vec<Cell>,
    nations: Vec<Cell>,
}

impl ImageLists {
    pub fn from_images(images: Option<&[MenuImage]>) -> Self {
        let Some(images) = images else {
            return Self::default();
        };
        let present = |id, width, height| {
            images.iter().filter(|image| image.id == id).count() == 1
                && images.iter().any(|image| {
                    image.id == id
                        && image.width == width
                        && image.height == height
                        && image.rgba.len() == usize::from(width) * usize::from(height) * 4
                })
        };
        let mut lists = Self::default();
        //4955d3 splits the initial bitmap by the declared cell width; the
        //growth argument reserves capacity without adding blank cells.
        if present(340, 572, 18) {
            append(&mut lists.small, 340, 572, 22, 18);
        }
        if present(341, 968, 18) && NATION_STRIPS.iter().all(|id| present(*id, 572, 18)) {
            append(&mut lists.large, 341, 968, 44, 18);
            for id in NATION_STRIPS {
                append(&mut lists.large, id, 572, 44, 18);
            }
        }
        if present(394, 1320, 36) && present(395, 970, 36) {
            append(&mut lists.nations, 394, 1320, 44, 36);
            append(&mut lists.nations, 395, 970, 44, 36);
        }
        lists
    }

    pub fn cell(&self, list: List, index: usize) -> Option<Cell> {
        let cells = match list {
            List::Small => &self.small,
            List::Large => &self.large,
            List::Nations => &self.nations,
        };
        cells.get(index).copied()
    }
}

fn append(cells: &mut Vec<Cell>, bitmap: u16, strip_width: u16, width: u16, height: u16) {
    for index in 0..strip_width / width {
        cells.push(Cell {
            bitmap,
            x: index * width,
            width,
            height,
            strip_width,
        });
    }
}

///44a876/465635 append thirteen player states per Nation after341's22 cells.
/// The selected recipient keeps the even state; an unchecked one uses the
/// adjacent odd state. Team ownership is presentation input, never authority.
pub(crate) fn player_index(nation: u8, teams: Option<usize>, selected: bool) -> Option<usize> {
    if nation > 51 {
        return None;
    }
    let state = match teams {
        None => 0,
        Some(0) => 2,
        Some(_) => 4,
    };
    Some(
        if nation == 0 {
            20
        } else {
            22 + usize::from(nation) * 13
        } + state
            + usize::from(!selected),
    )
}
