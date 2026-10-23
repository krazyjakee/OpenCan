//! Nation flags drawn as vectors, so they stay crisp at any menu size.
//!
//! Each design is a short list of layers (stripes, blocks, bands, discs,
//! stars and simple emblem outlines) painted in order into the flag's
//! rectangle. Complex emblems are simplified. Nations without a design
//! (0, Unknown) keep the original frontend cell (`MenuArt::flag`).

use w2_ui as ui;
use w2_ui::{Color32, Pos2, Rect, pos2, vec2};

use super::art::MenuArt;

/// One layer of a flag. Points and rectangles are fractions of the flag (0..1
/// across from the hoist, 0..1 down); radii, band widths and emblem sizes are
/// fractions of its height, so discs stay round at any aspect.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// The whole flag in one colour.
    Field(Color32),
    /// Equal horizontal stripes, top to bottom.
    Rows(&'static [Color32]),
    /// Equal vertical stripes, hoist to fly.
    Columns(&'static [Color32]),
    /// `count` equal horizontal stripes alternating between two colours.
    Stripes(u8, Color32, Color32),
    /// A rectangle: left, top, right, bottom.
    Block(f32, f32, f32, f32, Color32),
    /// A convex polygon.
    Poly(&'static [(f32, f32)], Color32),
    /// A straight band from (x1, y1) to (x2, y2) of the given width.
    Band(f32, f32, f32, f32, f32, Color32),
    /// A disc: centre and radius.
    Disc(f32, f32, f32, Color32),
    /// A star with a point up: centre, outer radius, points, and the inner
    /// radius as a share of the outer.
    Star(f32, f32, f32, u8, f32, Color32),
    /// An emblem outline around a centre, scaled by the size. Listed
    /// clockwise, every edge in view of the centre (it is fanned from there).
    Fan(f32, f32, f32, &'static [(f32, f32)], Color32),
    /// Another design inside a rectangle (a canton).
    Inset(f32, f32, f32, f32, &'static [Part]),
    /// Petals in a pinwheel around a centre: radius and count.
    Petals(f32, f32, f32, u8, Color32),
    /// A chequerboard over a rectangle: columns and rows, the colour on the
    /// first cell and every other one.
    Checks(f32, f32, f32, f32, u8, u8, Color32),
    /// Five-pointed stars in staggered rows over a rectangle: rows, stars in
    /// the long rows (one fewer in between) and their radius.
    Starfield(f32, f32, f32, f32, u8, u8, f32, Color32),
}

use Part::*;

const WHITE: Color32 = Color32::WHITE;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The vector design for a nation index (the original's order: 1 the United
/// Kingdom, then the string table's nations from 393), if it has one.
pub fn design(nation: u8) -> Option<&'static [Part]> {
    Some(match nation {
        1 => UNITED_KINGDOM,
        2 => ARGENTINA,
        3 => AUSTRALIA,
        4 => AUSTRIA,
        5 => BELGIUM,
        6 => BRAZIL,
        7 => CANADA,
        8 => CROATIA,
        9 => BOSNIA_AND_HERZEGOVINA,
        10 => CYPRUS,
        11 => CZECHIA,
        12 => DENMARK,
        13 => FINLAND,
        14 => FRANCE,
        15 => GEORGIA,
        16 => GERMANY,
        17 => GREECE,
        18 => HONG_KONG,
        19 => HUNGARY,
        20 => ICELAND,
        21 => INDIA,
        22 => INDONESIA,
        23 => IRAN,
        24 => IRAQ,
        25 => IRELAND,
        26 => ISRAEL,
        27 => ITALY,
        28 => JAPAN,
        29 => LIECHTENSTEIN,
        30 => LUXEMBOURG,
        31 => MALAYSIA,
        32 => MALTA,
        33 => MEXICO,
        34 => MOROCCO,
        35 => NETHERLANDS,
        36 => NEW_ZEALAND,
        37 => NORWAY,
        38 => POLAND,
        39 => PORTUGAL,
        40 => PUERTO_RICO,
        41 => ROMANIA,
        42 => RUSSIA,
        43 => SINGAPORE,
        44 => SOUTH_AFRICA,
        45 => SPAIN,
        46 => SWEDEN,
        47 => SWITZERLAND,
        48 => TURKEY,
        49 => UNITED_STATES,
        _ => return None,
    })
}

/// How a nation's flag is drawn.
#[derive(Clone, Copy)]
pub enum Flag {
    Vector(&'static [Part]),
    /// A cell of the original frontend strips.
    Cell(ui::TextureId, Rect),
}

impl Flag {
    /// The vector design, or else the original cell once the art has loaded.
    pub fn of(art: &MenuArt, nation: u8) -> Option<Self> {
        design(nation).map(Self::Vector).or_else(|| {
            art.flag(usize::from(nation))
                .map(|(texture, uv)| Self::Cell(texture, uv))
        })
    }

    /// Fill `rect` with the flag.
    pub fn paint(self, painter: &ui::Painter, rect: Rect) {
        match self {
            Self::Vector(parts) => paint(painter, rect, parts),
            Self::Cell(texture, uv) => {
                painter.image(texture, rect, uv, Color32::WHITE);
            }
        }
    }
}

/// Paint `parts` in order into `rect`, clipped to it.
pub fn paint(painter: &ui::Painter, rect: Rect, parts: &[Part]) {
    let painter = painter.with_clip_rect(rect);
    let mut pen = Pen {
        mesh: ui::Mesh::default(),
        rect,
    };
    for part in parts {
        if let Inset(left, top, right, bottom, inner) = *part {
            // Its own clip: a canton's bands must not cross into the field.
            pen.flush(&painter);
            paint(
                &painter,
                Rect::from_min_max(pen.at(left, top), pen.at(right, bottom)),
                inner,
            );
        } else {
            pen.part(*part);
        }
    }
    pen.flush(&painter);
}

/// Triangles for one flag, in painting order.
struct Pen {
    mesh: ui::Mesh,
    rect: Rect,
}

impl Pen {
    fn flush(&mut self, painter: &ui::Painter) {
        if !self.mesh.is_empty() {
            painter.add(std::mem::take(&mut self.mesh));
        }
    }

    /// A point given as fractions of the flag.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(
            self.rect.left() + x * self.rect.width(),
            self.rect.top() + y * self.rect.height(),
        )
    }

    fn vertex(&mut self, pos: Pos2, color: Color32) {
        self.mesh.vertices.push(ui::Vertex {
            pos,
            uv: Pos2::ZERO,
            color,
        });
    }

    /// A convex polygon, fanned from its first point.
    fn convex(&mut self, points: impl IntoIterator<Item = Pos2>, colour: Color32) {
        let base = self.mesh.vertices.len() as u32;
        for point in points {
            self.vertex(point, colour);
        }
        let count = self.mesh.vertices.len() as u32 - base;
        for i in 1..count.saturating_sub(1) {
            self.mesh.indices.extend([base, base + i, base + i + 1]);
        }
    }

    /// A closed outline fanned from `centre`, which sees every edge.
    fn fan(&mut self, centre: Pos2, points: impl IntoIterator<Item = Pos2>, colour: Color32) {
        let base = self.mesh.vertices.len() as u32;
        self.vertex(centre, colour);
        for point in points {
            self.vertex(point, colour);
        }
        let count = self.mesh.vertices.len() as u32 - base - 1;
        for i in 0..count {
            let next = (i + 1) % count;
            self.mesh
                .indices
                .extend([base, base + 1 + i, base + 1 + next]);
        }
    }

    fn block(&mut self, left: f32, top: f32, right: f32, bottom: f32, colour: Color32) {
        let (a, b) = (self.at(left, top), self.at(right, bottom));
        self.convex([a, pos2(b.x, a.y), b, pos2(a.x, b.y)], colour);
    }

    /// A star with a point up; `radius` in points.
    fn star(&mut self, centre: Pos2, radius: f32, points: u8, inner: f32, colour: Color32) {
        let corners = 2 * u32::from(points);
        let step = std::f32::consts::PI / f32::from(points);
        self.fan(
            centre,
            (0..corners).map(|i| {
                let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * step;
                let reach = if i % 2 == 0 { radius } else { radius * inner };
                centre + vec2(angle.cos(), angle.sin()) * reach
            }),
            colour,
        );
    }

    fn part(&mut self, part: Part) {
        let height = self.rect.height();
        match part {
            Field(colour) => self.block(0.0, 0.0, 1.0, 1.0, colour),
            Rows(colours) => {
                let n = colours.len() as f32;
                for (i, colour) in colours.iter().enumerate() {
                    let i = i as f32;
                    self.block(0.0, i / n, 1.0, (i + 1.0) / n, *colour);
                }
            }
            Columns(colours) => {
                let n = colours.len() as f32;
                for (i, colour) in colours.iter().enumerate() {
                    let i = i as f32;
                    self.block(i / n, 0.0, (i + 1.0) / n, 1.0, *colour);
                }
            }
            Stripes(count, first, second) => {
                let n = f32::from(count);
                for i in 0..count {
                    let colour = if i % 2 == 0 { first } else { second };
                    let i = f32::from(i);
                    self.block(0.0, i / n, 1.0, (i + 1.0) / n, colour);
                }
            }
            Block(left, top, right, bottom, colour) => self.block(left, top, right, bottom, colour),
            Poly(points, colour) => {
                let points: Vec<Pos2> = points.iter().map(|&(x, y)| self.at(x, y)).collect();
                self.convex(points, colour);
            }
            Band(x1, y1, x2, y2, width, colour) => {
                let (a, b) = (self.at(x1, y1), self.at(x2, y2));
                let along = (b - a).normalized();
                let side = vec2(-along.y, along.x) * (width * height / 2.0);
                self.convex([a + side, b + side, b - side, a - side], colour);
            }
            Disc(x, y, radius, colour) => {
                let centre = self.at(x, y);
                let radius = radius * height;
                self.convex(
                    (0..48).map(|i| {
                        let angle = i as f32 * std::f32::consts::TAU / 48.0;
                        centre + vec2(angle.cos(), angle.sin()) * radius
                    }),
                    colour,
                );
            }
            Star(x, y, radius, points, inner, colour) => {
                self.star(self.at(x, y), radius * height, points, inner, colour);
            }
            Fan(x, y, size, outline, colour) => {
                let centre = self.at(x, y);
                let scale = size * height;
                self.fan(
                    centre,
                    outline.iter().map(|&(u, v)| centre + vec2(u, v) * scale),
                    colour,
                );
            }
            // Painted by `paint` under its own clip.
            Inset(..) => {}
            Petals(x, y, radius, count, colour) => {
                let centre = self.at(x, y);
                let radius = radius * height;
                for i in 0..count {
                    let angle = (-90.0 + f32::from(i) * 360.0 / f32::from(count)).to_radians();
                    let middle = centre + vec2(angle.cos(), angle.sin()) * (0.5 * radius);
                    // Each petal leans the same way: a pinwheel.
                    let (sin, cos) = (angle + 30f32.to_radians()).sin_cos();
                    self.convex(
                        (0..16).map(|j| {
                            let t = j as f32 * std::f32::consts::TAU / 16.0;
                            let (u, v) = (0.52 * radius * t.cos(), 0.26 * radius * t.sin());
                            middle + vec2(u * cos - v * sin, u * sin + v * cos)
                        }),
                        colour,
                    );
                }
            }
            Checks(left, top, right, bottom, columns, rows, colour) => {
                let width = (right - left) / f32::from(columns);
                let tall = (bottom - top) / f32::from(rows);
                for row in 0..rows {
                    for column in 0..columns {
                        if (row + column) % 2 == 0 {
                            let (x, y) = (
                                left + width * f32::from(column),
                                top + tall * f32::from(row),
                            );
                            self.block(x, y, x + width, y + tall, colour);
                        }
                    }
                }
            }
            Starfield(left, top, right, bottom, rows, columns, radius, colour) => {
                for row in 0..rows {
                    let shift = row % 2;
                    for column in 0..columns.saturating_sub(shift) {
                        let x = left
                            + (right - left) * f32::from(2 * column + 1 + shift)
                                / f32::from(2 * columns);
                        let y = top + (bottom - top) * (f32::from(row) + 0.5) / f32::from(rows);
                        self.star(self.at(x, y), radius * height, 5, 0.382, colour);
                    }
                }
            }
        }
    }
}

/// 1: United Kingdom.
const UNITED_KINGDOM: &[Part] = &[
    Field(rgb(1, 33, 105)),
    Band(0.0, 0.0, 1.0, 1.0, 0.2, WHITE),
    Band(0.0, 1.0, 1.0, 0.0, 0.2, WHITE),
    Band(0.0, 0.0, 1.0, 1.0, 0.067, rgb(200, 16, 46)),
    Band(0.0, 1.0, 1.0, 0.0, 0.067, rgb(200, 16, 46)),
    Band(0.5, 0.0, 0.5, 1.0, 0.333, WHITE),
    Band(0.0, 0.5, 1.0, 0.5, 0.333, WHITE),
    Band(0.5, 0.0, 0.5, 1.0, 0.2, rgb(200, 16, 46)),
    Band(0.0, 0.5, 1.0, 0.5, 0.2, rgb(200, 16, 46)),
];

/// 2: Argentina.
const ARGENTINA: &[Part] = &[
    Rows(&[rgb(116, 172, 223), WHITE, rgb(116, 172, 223)]),
    Star(0.5, 0.5, 0.15, 16, 0.6, rgb(246, 180, 14)),
    Disc(0.5, 0.5, 0.085, rgb(246, 180, 14)),
];

/// 3: Australia.
const AUSTRALIA: &[Part] = &[
    Field(rgb(0, 0, 139)),
    Inset(0.0, 0.0, 0.5, 0.5, UNITED_KINGDOM),
    Star(0.25, 0.76, 0.14, 7, 0.45, WHITE),
    Star(0.76, 0.83, 0.075, 7, 0.45, WHITE),
    Star(0.62, 0.43, 0.075, 7, 0.45, WHITE),
    Star(0.76, 0.17, 0.075, 7, 0.45, WHITE),
    Star(0.88, 0.37, 0.075, 7, 0.45, WHITE),
    Star(0.81, 0.53, 0.04, 5, 0.382, WHITE),
];

/// 4: Austria.
const AUSTRIA: &[Part] = &[Rows(&[rgb(200, 16, 46), WHITE, rgb(200, 16, 46)])];

/// 5: Belgium.
const BELGIUM: &[Part] = &[Columns(&[
    rgb(24, 24, 24),
    rgb(253, 218, 36),
    rgb(239, 51, 64),
])];

/// 6: Brazil.
const BRAZIL: &[Part] = &[
    Field(rgb(0, 156, 59)),
    Poly(
        &[(0.085, 0.5), (0.5, 0.12), (0.915, 0.5), (0.5, 0.88)],
        rgb(255, 223, 0),
    ),
    Disc(0.5, 0.5, 0.25, rgb(0, 39, 118)),
    Band(0.36, 0.45, 0.64, 0.55, 0.04, WHITE),
];

/// 7: Canada.
const CANADA: &[Part] = &[
    Field(WHITE),
    Block(0.0, 0.0, 0.25, 1.0, rgb(216, 6, 33)),
    Block(0.75, 0.0, 1.0, 1.0, rgb(216, 6, 33)),
    Fan(0.5, 0.52, 0.36, MAPLE_LEAF, rgb(216, 6, 33)),
];

/// 8: Croatia.
const CROATIA: &[Part] = &[
    Rows(&[rgb(255, 0, 0), WHITE, rgb(23, 23, 150)]),
    Block(0.41, 0.3, 0.59, 0.65, WHITE),
    Checks(0.41, 0.3, 0.59, 0.65, 5, 7, rgb(255, 0, 0)),
];

/// 9: Bosnia and Herzegovina.
const BOSNIA_AND_HERZEGOVINA: &[Part] = &[
    Field(rgb(0, 35, 149)),
    Poly(&[(0.26, 0.0), (0.74, 0.0), (0.74, 1.0)], rgb(254, 203, 0)),
    Star(0.16, 0.0, 0.06, 5, 0.382, WHITE),
    Star(0.22, 0.125, 0.06, 5, 0.382, WHITE),
    Star(0.28, 0.25, 0.06, 5, 0.382, WHITE),
    Star(0.34, 0.375, 0.06, 5, 0.382, WHITE),
    Star(0.4, 0.5, 0.06, 5, 0.382, WHITE),
    Star(0.46, 0.625, 0.06, 5, 0.382, WHITE),
    Star(0.52, 0.75, 0.06, 5, 0.382, WHITE),
    Star(0.58, 0.875, 0.06, 5, 0.382, WHITE),
    Star(0.64, 1.0, 0.06, 5, 0.382, WHITE),
];

/// 10: Cyprus.
const CYPRUS: &[Part] = &[
    Field(WHITE),
    Fan(0.5, 0.42, 0.2, CYPRUS_ISLAND, rgb(215, 124, 0)),
    Band(0.33, 0.66, 0.47, 0.72, 0.045, rgb(75, 94, 32)),
    Band(0.53, 0.72, 0.67, 0.66, 0.045, rgb(75, 94, 32)),
];

/// 11: Czechia.
const CZECHIA: &[Part] = &[
    Rows(&[WHITE, rgb(215, 20, 26)]),
    Poly(&[(0.0, 0.0), (0.5, 0.5), (0.0, 1.0)], rgb(17, 69, 126)),
];

/// 12: Denmark.
const DENMARK: &[Part] = &[
    Field(rgb(200, 16, 46)),
    Band(0.37, 0.0, 0.37, 1.0, 0.143, WHITE),
    Band(0.0, 0.5, 1.0, 0.5, 0.143, WHITE),
];

/// 13: Finland.
const FINLAND: &[Part] = &[
    Field(WHITE),
    Band(0.36, 0.0, 0.36, 1.0, 0.273, rgb(0, 47, 108)),
    Band(0.0, 0.5, 1.0, 0.5, 0.273, rgb(0, 47, 108)),
];

/// 14: France.
const FRANCE: &[Part] = &[Columns(&[rgb(0, 85, 164), WHITE, rgb(239, 65, 53)])];

/// 15: Georgia.
const GEORGIA: &[Part] = &[
    Field(WHITE),
    Band(0.5, 0.0, 0.5, 1.0, 0.2, rgb(255, 0, 0)),
    Band(0.0, 0.5, 1.0, 0.5, 0.2, rgb(255, 0, 0)),
    Fan(0.2, 0.2, 0.09, GREEK_CROSS, rgb(255, 0, 0)),
    Fan(0.8, 0.2, 0.09, GREEK_CROSS, rgb(255, 0, 0)),
    Fan(0.2, 0.8, 0.09, GREEK_CROSS, rgb(255, 0, 0)),
    Fan(0.8, 0.8, 0.09, GREEK_CROSS, rgb(255, 0, 0)),
];

/// 16: Germany.
const GERMANY: &[Part] = &[Rows(&[rgb(0, 0, 0), rgb(221, 0, 0), rgb(255, 206, 0)])];

/// 17: Greece.
const GREECE: &[Part] = &[
    Stripes(9, rgb(13, 94, 175), WHITE),
    Block(0.0, 0.0, 0.4, 0.556, rgb(13, 94, 175)),
    Band(0.2, 0.0, 0.2, 0.556, 0.111, WHITE),
    Band(0.0, 0.278, 0.4, 0.278, 0.111, WHITE),
];

/// 18: Hong Kong.
const HONG_KONG: &[Part] = &[Field(rgb(222, 41, 16)), Petals(0.5, 0.5, 0.33, 5, WHITE)];

/// 19: Hungary.
const HUNGARY: &[Part] = &[Rows(&[rgb(205, 42, 62), WHITE, rgb(67, 111, 77)])];

/// 20: Iceland.
const ICELAND: &[Part] = &[
    Field(rgb(2, 82, 156)),
    Band(0.36, 0.0, 0.36, 1.0, 0.222, WHITE),
    Band(0.0, 0.5, 1.0, 0.5, 0.222, WHITE),
    Band(0.36, 0.0, 0.36, 1.0, 0.111, rgb(220, 30, 53)),
    Band(0.0, 0.5, 1.0, 0.5, 0.111, rgb(220, 30, 53)),
];

/// 21: India.
const INDIA: &[Part] = &[
    Rows(&[rgb(255, 153, 51), WHITE, rgb(19, 136, 8)]),
    Disc(0.5, 0.5, 0.135, rgb(0, 0, 128)),
    Disc(0.5, 0.5, 0.115, WHITE),
    Star(0.5, 0.5, 0.115, 24, 0.15, rgb(0, 0, 128)),
    Disc(0.5, 0.5, 0.03, rgb(0, 0, 128)),
];

/// 22: Indonesia.
const INDONESIA: &[Part] = &[Rows(&[rgb(206, 17, 38), WHITE])];

/// 23: Iran.
const IRAN: &[Part] = &[
    Rows(&[rgb(35, 159, 64), WHITE, rgb(218, 0, 0)]),
    Disc(0.5, 0.5, 0.11, rgb(218, 0, 0)),
    Disc(0.5, 0.46, 0.095, WHITE),
    Band(0.5, 0.38, 0.5, 0.62, 0.035, rgb(218, 0, 0)),
];

/// 24: Iraq.
const IRAQ: &[Part] = &[
    Rows(&[rgb(206, 17, 38), WHITE, rgb(0, 0, 0)]),
    Band(0.36, 0.56, 0.64, 0.56, 0.035, rgb(0, 122, 61)),
    Band(0.4, 0.44, 0.4, 0.56, 0.035, rgb(0, 122, 61)),
    Band(0.5, 0.42, 0.5, 0.56, 0.035, rgb(0, 122, 61)),
    Band(0.6, 0.44, 0.6, 0.56, 0.035, rgb(0, 122, 61)),
];

/// 25: Ireland.
const IRELAND: &[Part] = &[Columns(&[rgb(22, 155, 98), WHITE, rgb(255, 136, 62)])];

/// 26: Israel.
const ISRAEL: &[Part] = &[
    Field(WHITE),
    Block(0.0, 0.1, 1.0, 0.24, rgb(0, 56, 184)),
    Block(0.0, 0.76, 1.0, 0.9, rgb(0, 56, 184)),
    Fan(0.5, 0.5, 0.21, TRIANGLE_UP, rgb(0, 56, 184)),
    Fan(0.5, 0.5, 0.155, TRIANGLE_UP, WHITE),
    Fan(0.5, 0.5, 0.21, TRIANGLE_DOWN, rgb(0, 56, 184)),
    Fan(0.5, 0.5, 0.155, TRIANGLE_DOWN, WHITE),
];

/// 27: Italy.
const ITALY: &[Part] = &[Columns(&[rgb(0, 146, 70), WHITE, rgb(206, 43, 55)])];

/// 28: Japan.
const JAPAN: &[Part] = &[Field(WHITE), Disc(0.5, 0.5, 0.3, rgb(188, 0, 45))];

/// 29: Liechtenstein.
const LIECHTENSTEIN: &[Part] = &[
    Rows(&[rgb(0, 43, 127), rgb(206, 17, 38)]),
    Fan(0.25, 0.3, 0.1, CROWN, rgb(255, 215, 0)),
];

/// 30: Luxembourg.
const LUXEMBOURG: &[Part] = &[Rows(&[rgb(237, 41, 57), WHITE, rgb(0, 161, 222)])];

/// 31: Malaysia.
const MALAYSIA: &[Part] = &[
    Stripes(14, rgb(204, 0, 1), WHITE),
    Block(0.0, 0.0, 0.5, 0.571, rgb(1, 0, 102)),
    Disc(0.19, 0.285, 0.19, rgb(255, 204, 0)),
    Disc(0.23, 0.285, 0.16, rgb(1, 0, 102)),
    Star(0.37, 0.285, 0.14, 14, 0.45, rgb(255, 204, 0)),
];

/// 32: Malta.
const MALTA: &[Part] = &[
    Columns(&[WHITE, rgb(207, 20, 43)]),
    Fan(0.12, 0.17, 0.11, GREEK_CROSS, rgb(160, 160, 160)),
];

/// 33: Mexico.
const MEXICO: &[Part] = &[
    Columns(&[rgb(0, 104, 71), WHITE, rgb(206, 17, 38)]),
    Disc(0.5, 0.52, 0.15, rgb(0, 104, 71)),
    Disc(0.5, 0.48, 0.14, WHITE),
    Disc(0.5, 0.47, 0.095, rgb(140, 90, 40)),
];

/// 34: Morocco.
const MOROCCO: &[Part] = &[
    Field(rgb(193, 39, 45)),
    Star(0.5, 0.52, 0.3, 5, 0.382, rgb(0, 98, 51)),
    Star(0.5, 0.52, 0.2, 5, 0.382, rgb(193, 39, 45)),
];

/// 35: Netherlands.
const NETHERLANDS: &[Part] = &[Rows(&[rgb(174, 28, 40), WHITE, rgb(33, 70, 139)])];

/// 36: New Zealand.
const NEW_ZEALAND: &[Part] = &[
    Field(rgb(1, 33, 105)),
    Inset(0.0, 0.0, 0.5, 0.5, UNITED_KINGDOM),
    Star(0.75, 0.8, 0.085, 5, 0.382, WHITE),
    Star(0.75, 0.8, 0.06, 5, 0.382, rgb(200, 16, 46)),
    Star(0.63, 0.43, 0.075, 5, 0.382, WHITE),
    Star(0.63, 0.43, 0.052, 5, 0.382, rgb(200, 16, 46)),
    Star(0.87, 0.38, 0.065, 5, 0.382, WHITE),
    Star(0.87, 0.38, 0.045, 5, 0.382, rgb(200, 16, 46)),
    Star(0.75, 0.16, 0.075, 5, 0.382, WHITE),
    Star(0.75, 0.16, 0.052, 5, 0.382, rgb(200, 16, 46)),
];

/// 37: Norway.
const NORWAY: &[Part] = &[
    Field(rgb(186, 12, 47)),
    Band(0.364, 0.0, 0.364, 1.0, 0.25, WHITE),
    Band(0.0, 0.5, 1.0, 0.5, 0.25, WHITE),
    Band(0.364, 0.0, 0.364, 1.0, 0.125, rgb(0, 32, 91)),
    Band(0.0, 0.5, 1.0, 0.5, 0.125, rgb(0, 32, 91)),
];

/// 38: Poland.
const POLAND: &[Part] = &[Rows(&[WHITE, rgb(220, 20, 60)])];

/// 39: Portugal.
const PORTUGAL: &[Part] = &[
    Columns(&[
        rgb(0, 102, 0),
        rgb(0, 102, 0),
        rgb(255, 0, 0),
        rgb(255, 0, 0),
        rgb(255, 0, 0),
    ]),
    Disc(0.4, 0.5, 0.19, rgb(255, 204, 0)),
    Disc(0.4, 0.5, 0.15, rgb(255, 0, 0)),
    Block(0.35, 0.36, 0.45, 0.63, rgb(255, 0, 0)),
    Block(0.365, 0.385, 0.435, 0.6, WHITE),
    Band(0.4, 0.42, 0.4, 0.57, 0.035, rgb(0, 51, 153)),
    Band(0.38, 0.49, 0.42, 0.49, 0.035, rgb(0, 51, 153)),
];

/// 40: Puerto Rico.
const PUERTO_RICO: &[Part] = &[
    Stripes(5, rgb(237, 0, 0), WHITE),
    Poly(&[(0.0, 0.0), (0.45, 0.5), (0.0, 1.0)], rgb(0, 80, 240)),
    Star(0.15, 0.5, 0.13, 5, 0.382, WHITE),
];

/// 41: Romania.
const ROMANIA: &[Part] = &[Columns(&[
    rgb(0, 43, 127),
    rgb(252, 209, 22),
    rgb(206, 17, 38),
])];

/// 42: Russia.
const RUSSIA: &[Part] = &[Rows(&[WHITE, rgb(0, 57, 166), rgb(213, 43, 30)])];

/// 43: Singapore.
const SINGAPORE: &[Part] = &[
    Rows(&[rgb(239, 51, 64), WHITE]),
    Disc(0.19, 0.25, 0.165, WHITE),
    Disc(0.24, 0.25, 0.15, rgb(239, 51, 64)),
    Star(0.3, 0.14, 0.035, 5, 0.382, WHITE),
    Star(0.37, 0.215, 0.035, 5, 0.382, WHITE),
    Star(0.345, 0.32, 0.035, 5, 0.382, WHITE),
    Star(0.255, 0.32, 0.035, 5, 0.382, WHITE),
    Star(0.23, 0.215, 0.035, 5, 0.382, WHITE),
];

/// 44: South Africa.
const SOUTH_AFRICA: &[Part] = &[
    Rows(&[rgb(224, 60, 49), rgb(0, 35, 149)]),
    Band(-0.05, -0.06, 0.42, 0.5, 0.333, WHITE),
    Band(-0.05, 1.06, 0.42, 0.5, 0.333, WHITE),
    Band(0.42, 0.5, 1.0, 0.5, 0.333, WHITE),
    Disc(0.42, 0.5, 0.1665, WHITE),
    Band(-0.05, -0.06, 0.42, 0.5, 0.2, rgb(0, 119, 73)),
    Band(-0.05, 1.06, 0.42, 0.5, 0.2, rgb(0, 119, 73)),
    Band(0.42, 0.5, 1.0, 0.5, 0.2, rgb(0, 119, 73)),
    Disc(0.42, 0.5, 0.1, rgb(0, 119, 73)),
    Poly(&[(0.0, 0.12), (0.34, 0.5), (0.0, 0.88)], rgb(255, 184, 28)),
    Poly(&[(0.0, 0.2), (0.27, 0.5), (0.0, 0.8)], rgb(0, 0, 0)),
];

/// 45: Spain.
const SPAIN: &[Part] = &[Rows(&[
    rgb(170, 21, 27),
    rgb(241, 191, 0),
    rgb(241, 191, 0),
    rgb(170, 21, 27),
])];

/// 46: Sweden.
const SWEDEN: &[Part] = &[
    Field(rgb(0, 106, 167)),
    Band(0.375, 0.0, 0.375, 1.0, 0.2, rgb(254, 204, 0)),
    Band(0.0, 0.5, 1.0, 0.5, 0.2, rgb(254, 204, 0)),
];

/// 47: Switzerland.
const SWITZERLAND: &[Part] = &[
    Field(rgb(218, 41, 28)),
    Fan(0.5, 0.5, 0.31, GREEK_CROSS, WHITE),
];

/// 48: Turkey.
const TURKEY: &[Part] = &[
    Field(rgb(227, 10, 23)),
    Disc(0.39, 0.5, 0.25, WHITE),
    Disc(0.44, 0.5, 0.2, rgb(227, 10, 23)),
    Star(0.61, 0.5, 0.125, 5, 0.382, WHITE),
];

/// 49: United States.
const UNITED_STATES: &[Part] = &[
    Stripes(13, rgb(178, 34, 52), WHITE),
    Block(0.0, 0.0, 0.45, 0.538, rgb(60, 59, 110)),
    Starfield(0.0, 0.0, 0.45, 0.538, 9, 6, 0.024, WHITE),
];

// Emblem outlines, in units of their size around the centre (x right, y
// down), clockwise.

#[rustfmt::skip]
const MAPLE_LEAF: &[(f32, f32)] = &[
    (-0.04, 0.85), (-0.022, 0.422), (-0.077, 0.373), (-0.504, 0.448), (-0.446, 0.289),
    (-0.456, 0.253), (-0.923, -0.125), (-0.818, -0.174), (-0.801, -0.214), (-0.893, -0.497),
    (-0.624, -0.44), (-0.588, -0.459), (-0.536, -0.582), (-0.326, -0.356), (-0.271, -0.385),
    (-0.372, -0.907), (-0.21, -0.813), (-0.165, -0.826), (0.0, -1.15), (0.165, -0.826),
    (0.21, -0.813), (0.372, -0.907), (0.271, -0.385), (0.326, -0.356), (0.536, -0.582),
    (0.588, -0.459), (0.624, -0.44), (0.893, -0.497), (0.801, -0.214), (0.818, -0.174),
    (0.923, -0.125), (0.456, 0.253), (0.446, 0.289), (0.504, 0.448), (0.077, 0.373),
    (0.022, 0.422), (0.04, 0.85),
];

#[rustfmt::skip]
const GREEK_CROSS: &[(f32, f32)] = &[
    (-0.32, -1.0), (0.32, -1.0), (0.32, -0.32), (1.0, -0.32), (1.0, 0.32), (0.32, 0.32),
    (0.32, 1.0), (-0.32, 1.0), (-0.32, 0.32), (-1.0, 0.32), (-1.0, -0.32), (-0.32, -0.32),
];

#[rustfmt::skip]
const TRIANGLE_UP: &[(f32, f32)] = &[
    (0.0, -1.0), (0.866, 0.5), (-0.866, 0.5),
];

#[rustfmt::skip]
const TRIANGLE_DOWN: &[(f32, f32)] = &[
    (0.0, 1.0), (-0.866, -0.5), (0.866, -0.5),
];

#[rustfmt::skip]
const CYPRUS_ISLAND: &[(f32, f32)] = &[
    (-1.0, 0.1), (-0.9, -0.2), (-0.45, -0.3), (0.05, -0.35), (0.45, -0.55), (1.05, -0.95),
    (0.75, -0.45), (0.6, -0.05), (0.35, 0.3), (-0.1, 0.42), (-0.6, 0.45),
];

#[rustfmt::skip]
const CROWN: &[(f32, f32)] = &[
    (-1.0, -1.0), (-0.45, -0.55), (0.0, -1.3), (0.45, -0.55), (1.0, -1.0), (0.8, 0.1),
    (-0.8, 0.1),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The nations the picker offers: 0 Unknown, then 1 to 49.
    const NATIONS: std::ops::RangeInclusive<u8> = 1..=49;

    #[test]
    fn every_nation_has_a_vector_flag_and_unknown_keeps_the_original() {
        for nation in NATIONS {
            assert!(design(nation).is_some(), "nation {nation}");
        }
        assert!(design(0).is_none(), "Unknown keeps the original cell");
        assert!(design(50).is_none());
        // Vector flags need no game art; the fallback waits for the cells.
        let art = MenuArt::default();
        assert!(matches!(Flag::of(&art, 1), Some(Flag::Vector(_))));
        assert!(Flag::of(&art, 0).is_none());
    }

    #[test]
    fn designs_start_with_a_full_ground_and_emblems_fan_cleanly() {
        for nation in NATIONS {
            let parts = design(nation).unwrap();
            assert!(
                matches!(parts[0], Field(_) | Rows(_) | Columns(_) | Stripes(..)),
                "nation {nation} leaves a gap"
            );
            for part in parts {
                if let Fan(_, _, _, outline, _) = part {
                    for (i, a) in outline.iter().enumerate() {
                        let b = outline[(i + 1) % outline.len()];
                        assert!(
                            a.0 * b.1 - a.1 * b.0 > 0.0,
                            "nation {nation}: edge {i} is hidden from the centre"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_flag_builds_valid_triangles_over_its_rectangle() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(44.0, 36.0));
        for nation in NATIONS {
            let mut pen = Pen {
                mesh: ui::Mesh::default(),
                rect,
            };
            for part in design(nation).unwrap() {
                pen.part(*part);
            }
            let mesh = pen.mesh;
            assert_eq!(mesh.indices.len() % 3, 0, "nation {nation}");
            assert!(mesh.indices.len() >= 6, "nation {nation}");
            assert!(
                mesh.indices
                    .iter()
                    .all(|&i| (i as usize) < mesh.vertices.len()),
                "nation {nation}"
            );
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite()),
                "nation {nation}"
            );
            let bounds = mesh.calc_bounds();
            assert!(
                bounds.expand(0.01).contains_rect(rect),
                "nation {nation} does not cover its flag"
            );
        }
    }
}
