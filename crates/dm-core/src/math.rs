//! Small vector type and generic interpolation trait.

use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};

/// A 2D vector / point in pixels.
///
/// Deserializes from `[x, y]`, `{ "x": .., "y": .. }` or a single number (`s` -> `[s, s]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec2Repr", into = "[f64; 2]")]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Vec2Repr {
    Arr([f64; 2]),
    Obj { x: f64, y: f64 },
    Scalar(f64),
}

impl From<Vec2Repr> for Vec2 {
    fn from(r: Vec2Repr) -> Self {
        match r {
            Vec2Repr::Arr([x, y]) => Vec2 { x, y },
            Vec2Repr::Obj { x, y } => Vec2 { x, y },
            Vec2Repr::Scalar(s) => Vec2 { x: s, y: s },
        }
    }
}

impl From<Vec2> for [f64; 2] {
    fn from(v: Vec2) -> Self {
        [v.x, v.y]
    }
}

impl From<(f64, f64)> for Vec2 {
    fn from((x, y): (f64, f64)) -> Self {
        Vec2 { x, y }
    }
}

impl From<[f64; 2]> for Vec2 {
    fn from([x, y]: [f64; 2]) -> Self {
        Vec2 { x, y }
    }
}

/// Shorthand for [`Vec2::new`].
#[inline]
pub const fn vec2(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}

impl Vec2 {
    pub const ZERO: Vec2 = Vec2 { x: 0.0, y: 0.0 };
    pub const ONE: Vec2 = Vec2 { x: 1.0, y: 1.0 };
    pub const HALF: Vec2 = Vec2 { x: 0.5, y: 0.5 };

    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Vec2 { x, y }
    }

    #[inline]
    pub const fn splat(v: f64) -> Self {
        Vec2 { x: v, y: v }
    }

    /// Unit vector pointing at `degrees` (0 = +x, 90 = +y / down on screen).
    #[inline]
    pub fn from_angle(degrees: f64) -> Self {
        let r = degrees.to_radians();
        Vec2::new(r.cos(), r.sin())
    }

    #[inline]
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    #[inline]
    pub fn dot(self, o: Vec2) -> f64 {
        self.x * o.x + self.y * o.y
    }

    /// Angle of the vector in degrees.
    #[inline]
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x).to_degrees()
    }

    #[inline]
    pub fn normalize(self) -> Vec2 {
        let l = self.length();
        if l > 0.0 { self / l } else { Vec2::ZERO }
    }

    /// Rotate around the origin by `degrees`.
    #[inline]
    pub fn rotate(self, degrees: f64) -> Vec2 {
        let (s, c) = degrees.to_radians().sin_cos();
        Vec2::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }

    #[inline]
    pub fn distance(self, o: Vec2) -> f64 {
        (self - o).length()
    }

    /// Component-wise multiply.
    #[inline]
    pub fn mul_v(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x * o.x, self.y * o.y)
    }
}

impl Add for Vec2 {
    type Output = Vec2;
    #[inline]
    fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Vec2 {
    type Output = Vec2;
    #[inline]
    fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for Vec2 {
    type Output = Vec2;
    #[inline]
    fn mul(self, s: f64) -> Vec2 {
        Vec2::new(self.x * s, self.y * s)
    }
}
impl Mul<Vec2> for f64 {
    type Output = Vec2;
    #[inline]
    fn mul(self, v: Vec2) -> Vec2 {
        v * self
    }
}
impl Div<f64> for Vec2 {
    type Output = Vec2;
    #[inline]
    fn div(self, s: f64) -> Vec2 {
        Vec2::new(self.x / s, self.y / s)
    }
}
impl Neg for Vec2 {
    type Output = Vec2;
    #[inline]
    fn neg(self) -> Vec2 {
        Vec2::new(-self.x, -self.y)
    }
}
impl AddAssign for Vec2 {
    #[inline]
    fn add_assign(&mut self, o: Vec2) {
        self.x += o.x;
        self.y += o.y;
    }
}
impl SubAssign for Vec2 {
    #[inline]
    fn sub_assign(&mut self, o: Vec2) {
        self.x -= o.x;
        self.y -= o.y;
    }
}
impl MulAssign<f64> for Vec2 {
    #[inline]
    fn mul_assign(&mut self, s: f64) {
        self.x *= s;
        self.y *= s;
    }
}

/// Linear interpolation between two scalars.
#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Clamp to `0..=1`.
#[inline]
pub fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// Linearly remap `v` from `[a, b]` to `[c, d]` without clamping.
#[inline]
pub fn remap(v: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    if (b - a).abs() < f64::EPSILON {
        return c;
    }
    c + (v - a) / (b - a) * (d - c)
}

/// Values that can be blended. Implemented for numbers, [`Vec2`] and [`crate::Color`].
pub trait Lerp: Clone {
    fn lerp(&self, other: &Self, t: f64) -> Self;
}

impl Lerp for f64 {
    #[inline]
    fn lerp(&self, other: &Self, t: f64) -> Self {
        lerp(*self, *other, t)
    }
}

impl Lerp for f32 {
    #[inline]
    fn lerp(&self, other: &Self, t: f64) -> Self {
        (*self as f64 + (*other as f64 - *self as f64) * t) as f32
    }
}

impl Lerp for Vec2 {
    #[inline]
    fn lerp(&self, other: &Self, t: f64) -> Self {
        Vec2::new(lerp(self.x, other.x, t), lerp(self.y, other.y, t))
    }
}

impl<const N: usize> Lerp for [f64; N] {
    fn lerp(&self, other: &Self, t: f64) -> Self {
        let mut out = *self;
        for (o, (a, b)) in out.iter_mut().zip(self.iter().zip(other.iter())) {
            *o = lerp(*a, *b, t);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vec_ops() {
        let a = vec2(1.0, 2.0);
        let b = vec2(3.0, 4.0);
        assert_eq!(a + b, vec2(4.0, 6.0));
        assert_eq!(b - a, vec2(2.0, 2.0));
        assert_eq!(a * 2.0, vec2(2.0, 4.0));
        assert!((vec2(3.0, 4.0).length() - 5.0).abs() < 1e-12);
        let r = vec2(1.0, 0.0).rotate(90.0);
        assert!(r.x.abs() < 1e-12 && (r.y - 1.0).abs() < 1e-12);
    }

    #[test]
    fn vec_serde() {
        let a: Vec2 = serde_json::from_str("[1, 2]").unwrap();
        let b: Vec2 = serde_json::from_str(r#"{"x": 1, "y": 2}"#).unwrap();
        let c: Vec2 = serde_json::from_str("3").unwrap();
        assert_eq!(a, vec2(1.0, 2.0));
        assert_eq!(b, vec2(1.0, 2.0));
        assert_eq!(c, vec2(3.0, 3.0));
        assert_eq!(serde_json::to_string(&a).unwrap(), "[1.0,2.0]");
    }
}
