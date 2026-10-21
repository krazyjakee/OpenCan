use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}
pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}
impl Vec2 {
    pub const ZERO: Self = vec2(0.0, 0.0);
    pub const INFINITY: Self = vec2(f32::INFINITY, f32::INFINITY);
    pub const fn new(x: f32, y: f32) -> Self {
        vec2(x, y)
    }
    pub const fn splat(value: f32) -> Self {
        vec2(value, value)
    }
    pub fn length(self) -> f32 {
        self.length_sq().sqrt()
    }
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }
    pub fn normalized(self) -> Self {
        let n = self.length();
        if n > 0.0 { self / n } else { Self::ZERO }
    }
    pub fn min(self, other: Self) -> Self {
        vec2(self.x.min(other.x), self.y.min(other.y))
    }
    pub fn max(self, other: Self) -> Self {
        vec2(self.x.max(other.x), self.y.max(other.y))
    }
    pub fn to_pos2(self) -> Pos2 {
        pos2(self.x, self.y)
    }
    pub fn floor(self) -> Self {
        vec2(self.x.floor(), self.y.floor())
    }
    pub fn round(self) -> Self {
        vec2(self.x.round(), self.y.round())
    }
    pub fn max_elem(self) -> f32 {
        self.x.max(self.y)
    }
    pub fn abs(self) -> Self {
        vec2(self.x.abs(), self.y.abs())
    }
}
impl Add for Vec2 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        vec2(self.x + rhs.x, self.y + rhs.y)
    }
}
impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        vec2(self.x - rhs.x, self.y - rhs.y)
    }
}
impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        vec2(self.x * rhs, self.y * rhs)
    }
}
impl Mul<Vec2> for Vec2 {
    type Output = Self;
    fn mul(self, rhs: Vec2) -> Self {
        vec2(self.x * rhs.x, self.y * rhs.y)
    }
}
impl Mul<Vec2> for f32 {
    type Output = Vec2;
    fn mul(self, rhs: Vec2) -> Vec2 {
        rhs * self
    }
}
impl Div<f32> for Vec2 {
    type Output = Self;
    fn div(self, rhs: f32) -> Self {
        vec2(self.x / rhs, self.y / rhs)
    }
}
impl Neg for Vec2 {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}
impl AddAssign for Vec2 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}
impl SubAssign for Vec2 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}
impl From<[f32; 2]> for Vec2 {
    fn from(v: [f32; 2]) -> Self {
        vec2(v[0], v[1])
    }
}
impl From<(f32, f32)> for Vec2 {
    fn from(v: (f32, f32)) -> Self {
        vec2(v.0, v.1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos2 {
    pub x: f32,
    pub y: f32,
}
pub const fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2 { x, y }
}
impl Pos2 {
    pub const ZERO: Self = pos2(0.0, 0.0);
    pub const fn new(x: f32, y: f32) -> Self {
        pos2(x, y)
    }
    pub fn to_vec2(self) -> Vec2 {
        vec2(self.x, self.y)
    }
    pub fn distance(self, other: Self) -> f32 {
        (self - other).length()
    }
    pub fn min(self, other: Self) -> Self {
        pos2(self.x.min(other.x), self.y.min(other.y))
    }
    pub fn max(self, other: Self) -> Self {
        pos2(self.x.max(other.x), self.y.max(other.y))
    }
    pub fn floor(self) -> Self {
        pos2(self.x.floor(), self.y.floor())
    }
    pub fn round(self) -> Self {
        pos2(self.x.round(), self.y.round())
    }
}
impl Add<Vec2> for Pos2 {
    type Output = Self;
    fn add(self, rhs: Vec2) -> Self {
        pos2(self.x + rhs.x, self.y + rhs.y)
    }
}
impl Sub<Vec2> for Pos2 {
    type Output = Self;
    fn sub(self, rhs: Vec2) -> Self {
        pos2(self.x - rhs.x, self.y - rhs.y)
    }
}
impl Sub<Pos2> for Pos2 {
    type Output = Vec2;
    fn sub(self, rhs: Pos2) -> Vec2 {
        vec2(self.x - rhs.x, self.y - rhs.y)
    }
}
impl Mul<f32> for Pos2 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        pos2(self.x * rhs, self.y * rhs)
    }
}
impl Mul<Pos2> for f32 {
    type Output = Pos2;
    fn mul(self, rhs: Pos2) -> Pos2 {
        rhs * self
    }
}
impl Div<f32> for Pos2 {
    type Output = Self;
    fn div(self, rhs: f32) -> Self {
        pos2(self.x / rhs, self.y / rhs)
    }
}
impl AddAssign<Vec2> for Pos2 {
    fn add_assign(&mut self, rhs: Vec2) {
        *self = *self + rhs;
    }
}
impl SubAssign<Vec2> for Pos2 {
    fn sub_assign(&mut self, rhs: Vec2) {
        *self = *self - rhs;
    }
}
impl From<[f32; 2]> for Pos2 {
    fn from(v: [f32; 2]) -> Self {
        pos2(v[0], v[1])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Pos2,
    pub max: Pos2,
}
impl Default for Rect {
    fn default() -> Self {
        Self::NOTHING
    }
}
impl Rect {
    pub const NOTHING: Self = Self {
        min: pos2(f32::INFINITY, f32::INFINITY),
        max: pos2(f32::NEG_INFINITY, f32::NEG_INFINITY),
    };
    pub const fn from_min_max(min: Pos2, max: Pos2) -> Self {
        Self { min, max }
    }
    pub fn from_min_size(min: Pos2, size: Vec2) -> Self {
        Self {
            min,
            max: min + size,
        }
    }
    pub fn from_center_size(center: Pos2, size: Vec2) -> Self {
        Self::from_min_size(center - size * 0.5, size)
    }
    pub fn size(self) -> Vec2 {
        self.max - self.min
    }
    pub fn width(self) -> f32 {
        self.max.x - self.min.x
    }
    pub fn height(self) -> f32 {
        self.max.y - self.min.y
    }
    pub fn left(self) -> f32 {
        self.min.x
    }
    pub fn right(self) -> f32 {
        self.max.x
    }
    pub fn top(self) -> f32 {
        self.min.y
    }
    pub fn bottom(self) -> f32 {
        self.max.y
    }
    pub fn center(self) -> Pos2 {
        self.min + self.size() * 0.5
    }
    pub fn left_top(self) -> Pos2 {
        self.min
    }
    pub fn right_top(self) -> Pos2 {
        pos2(self.max.x, self.min.y)
    }
    pub fn left_bottom(self) -> Pos2 {
        pos2(self.min.x, self.max.y)
    }
    pub fn right_bottom(self) -> Pos2 {
        self.max
    }
    pub fn center_top(self) -> Pos2 {
        pos2(self.center().x, self.min.y)
    }
    pub fn center_bottom(self) -> Pos2 {
        pos2(self.center().x, self.max.y)
    }
    pub fn left_center(self) -> Pos2 {
        pos2(self.min.x, self.center().y)
    }
    pub fn contains(self, p: Pos2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn contains_rect(self, other: Self) -> bool {
        self.contains(other.min) && self.contains(other.max)
    }
    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
    }
    pub fn intersect(self, other: Self) -> Self {
        Self::from_min_max(self.min.max(other.min), self.max.min(other.max))
    }
    pub fn union(self, other: Self) -> Self {
        Self::from_min_max(self.min.min(other.min), self.max.max(other.max))
    }
    pub fn extend_with(&mut self, point: Pos2) {
        self.min = self.min.min(point);
        self.max = self.max.max(point);
    }
    pub fn translate(self, offset: Vec2) -> Self {
        Self::from_min_max(self.min + offset, self.max + offset)
    }
    pub fn expand(self, amount: f32) -> Self {
        self.expand2(Vec2::splat(amount))
    }
    pub fn expand2(self, amount: Vec2) -> Self {
        Self::from_min_max(self.min - amount, self.max + amount)
    }
    pub fn shrink(self, amount: f32) -> Self {
        self.expand(-amount)
    }
    pub fn shrink2(self, amount: Vec2) -> Self {
        self.expand2(-amount)
    }
    pub fn is_positive(self) -> bool {
        self.width() > 0.0 && self.height() > 0.0
    }
    pub fn is_finite(self) -> bool {
        self.min.x.is_finite()
            && self.min.y.is_finite()
            && self.max.x.is_finite()
            && self.max.y.is_finite()
    }
    pub fn set_width(&mut self, width: f32) {
        self.max.x = self.min.x + width;
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Align {
    #[default]
    Min,
    Center,
    Max,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Align2(pub [Align; 2]);
impl Align2 {
    pub const LEFT_TOP: Self = Self([Align::Min, Align::Min]);
    pub const LEFT_CENTER: Self = Self([Align::Min, Align::Center]);
    pub const LEFT_BOTTOM: Self = Self([Align::Min, Align::Max]);
    pub const CENTER_CENTER: Self = Self([Align::Center, Align::Center]);
    pub const CENTER_BOTTOM: Self = Self([Align::Center, Align::Max]);
    pub const RIGHT_CENTER: Self = Self([Align::Max, Align::Center]);
    pub const RIGHT_TOP: Self = Self([Align::Max, Align::Min]);
    pub fn anchor_rect(self, rect: Rect) -> Rect {
        let f = |a| match a {
            Align::Min => 0.0,
            Align::Center => 0.5,
            Align::Max => 1.0,
        };
        Rect::from_min_size(
            rect.min - vec2(rect.width() * f(self.0[0]), rect.height() * f(self.0[1])),
            rect.size(),
        )
    }
}
