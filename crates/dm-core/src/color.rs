//! sRGB colors with straight alpha and perceptual mixing.

use crate::math::Lerp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// An sRGB color with straight (non-premultiplied) alpha. Components are `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Default for Color {
    fn default() -> Self {
        Color::BLACK
    }
}

impl Color {
    pub const TRANSPARENT: Color = Color::new(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Color = Color::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
    pub const RED: Color = Color::rgb(239, 68, 68);
    pub const ORANGE: Color = Color::rgb(249, 115, 22);
    pub const YELLOW: Color = Color::rgb(250, 204, 21);
    pub const GREEN: Color = Color::rgb(34, 197, 94);
    pub const TEAL: Color = Color::rgb(20, 184, 166);
    pub const CYAN: Color = Color::rgb(6, 182, 212);
    pub const BLUE: Color = Color::rgb(59, 130, 246);
    pub const INDIGO: Color = Color::rgb(99, 102, 241);
    pub const PURPLE: Color = Color::rgb(168, 85, 247);
    pub const PINK: Color = Color::rgb(236, 72, 153);
    pub const GRAY: Color = Color::rgb(107, 114, 128);

    /// Build from float components (`0.0..=1.0`).
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Color { r, g, b, a }
    }

    /// Build an opaque color from 8-bit components.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color::rgba(r, g, b, 1.0)
    }

    /// Build from 8-bit components and a float alpha (`0.0..=1.0`), like CSS `rgba()`.
    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Color {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    /// Parse `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
    ///
    /// # Panics
    /// Panics on malformed input. Use [`Color::try_hex`] for fallible parsing.
    pub fn hex(s: &str) -> Self {
        Color::try_hex(s).unwrap_or_else(|| panic!("invalid hex color: {s:?}"))
    }

    /// Fallible version of [`Color::hex`].
    pub fn try_hex(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if !h.is_ascii() {
            return None;
        }
        let nib = |i: usize| u8::from_str_radix(&h[i..i + 1], 16).ok().map(|v| v * 17);
        let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        let (r, g, b, a) = match h.len() {
            3 => (nib(0)?, nib(1)?, nib(2)?, 255),
            4 => (nib(0)?, nib(1)?, nib(2)?, nib(3)?),
            6 => (byte(0)?, byte(2)?, byte(4)?, 255),
            8 => (byte(0)?, byte(2)?, byte(4)?, byte(6)?),
            _ => return None,
        };
        Some(Color::rgba(r, g, b, a as f32 / 255.0))
    }

    /// HSL color. `h` in degrees, `s` and `l` in `0.0..=1.0`.
    pub fn hsl(h: f64, s: f64, l: f64) -> Self {
        Color::hsla(h, s, l, 1.0)
    }

    /// HSL color with alpha.
    pub fn hsla(h: f64, s: f64, l: f64, a: f64) -> Self {
        let h = h.rem_euclid(360.0) / 360.0;
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);
        if s == 0.0 {
            return Color::new(l as f32, l as f32, l as f32, a as f32);
        }
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        let hue = |mut t: f64| {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        Color::new(
            hue(h + 1.0 / 3.0) as f32,
            hue(h) as f32,
            hue(h - 1.0 / 3.0) as f32,
            a as f32,
        )
    }

    /// Same color with a new alpha.
    pub fn with_alpha(self, a: f64) -> Self {
        Color {
            a: a.clamp(0.0, 1.0) as f32,
            ..self
        }
    }

    /// Multiply the alpha by `factor`.
    pub fn fade(self, factor: f64) -> Self {
        Color {
            a: (self.a as f64 * factor).clamp(0.0, 1.0) as f32,
            ..self
        }
    }

    /// 8-bit RGBA (straight alpha).
    pub fn to_rgba8(self) -> [u8; 4] {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        [c(self.r), c(self.g), c(self.b), c(self.a)]
    }

    /// Perceptual mix in Oklab space (no muddy midpoints). `t = 0` is `self`, `t = 1` is `other`.
    pub fn mix(self, other: Color, t: f64) -> Color {
        let a = self.to_oklab();
        let b = other.to_oklab();
        let t32 = t as f32;
        let l = |x: f32, y: f32| x + (y - x) * t32;
        Color::from_oklab(
            [l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2])],
            l(self.a, other.a),
        )
    }

    /// Plain sRGB component mix.
    pub fn mix_srgb(self, other: Color, t: f64) -> Color {
        let t = t as f32;
        let l = |x: f32, y: f32| x + (y - x) * t;
        Color::new(
            l(self.r, other.r),
            l(self.g, other.g),
            l(self.b, other.b),
            l(self.a, other.a),
        )
    }

    /// Increase perceptual lightness by `amount` (`0.0..=1.0`).
    pub fn lighten(self, amount: f64) -> Color {
        let mut lab = self.to_oklab();
        lab[0] = (lab[0] + amount as f32).clamp(0.0, 1.0);
        Color::from_oklab(lab, self.a)
    }

    /// Decrease perceptual lightness by `amount` (`0.0..=1.0`).
    pub fn darken(self, amount: f64) -> Color {
        self.lighten(-amount)
    }

    /// Rotate hue in Oklch space by `degrees`.
    pub fn rotate_hue(self, degrees: f64) -> Color {
        let lab = self.to_oklab();
        let (s, c) = (degrees.to_radians() as f32).sin_cos();
        let a = lab[1] * c - lab[2] * s;
        let b = lab[1] * s + lab[2] * c;
        Color::from_oklab([lab[0], a, b], self.a)
    }

    /// Relative luminance (WCAG), useful for picking readable text colors.
    pub fn luminance(self) -> f64 {
        let [r, g, b] = self.to_linear();
        (0.2126 * r + 0.7152 * g + 0.0722 * b) as f64
    }

    /// Linear-light RGB components.
    pub fn to_linear(self) -> [f32; 3] {
        [
            srgb_to_linear(self.r),
            srgb_to_linear(self.g),
            srgb_to_linear(self.b),
        ]
    }

    /// Build from linear-light RGB components.
    pub fn from_linear(rgb: [f32; 3], a: f32) -> Color {
        Color::new(
            linear_to_srgb(rgb[0]),
            linear_to_srgb(rgb[1]),
            linear_to_srgb(rgb[2]),
            a,
        )
    }

    /// Convert to Oklab `[L, a, b]`.
    pub fn to_oklab(self) -> [f32; 3] {
        let [r, g, b] = self.to_linear();
        let l = 0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b;
        let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
        let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
        let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
        [
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        ]
    }

    /// Build from Oklab `[L, a, b]`.
    pub fn from_oklab(lab: [f32; 3], alpha: f32) -> Color {
        let [ll, a, b] = lab;
        let l = ll + 0.396_337_78 * a + 0.215_803_76 * b;
        let m = ll - 0.105_561_346 * a - 0.063_854_17 * b;
        let s = ll - 0.089_484_18 * a - 1.291_485_5 * b;
        let (l, m, s) = (l * l * l, m * m * m, s * s * s);
        let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
        let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
        let bb = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;
        Color::from_linear(
            [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), bb.clamp(0.0, 1.0)],
            alpha,
        )
    }

    fn named(name: &str) -> Option<Color> {
        Some(match name.to_ascii_lowercase().as_str() {
            "transparent" => Color::TRANSPARENT,
            "black" => Color::BLACK,
            "white" => Color::WHITE,
            "red" => Color::RED,
            "orange" => Color::ORANGE,
            "yellow" => Color::YELLOW,
            "green" => Color::GREEN,
            "teal" => Color::TEAL,
            "cyan" => Color::CYAN,
            "blue" => Color::BLUE,
            "indigo" => Color::INDIGO,
            "purple" => Color::PURPLE,
            "pink" => Color::PINK,
            "gray" | "grey" => Color::GRAY,
            _ => return None,
        })
    }
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

impl Lerp for Color {
    fn lerp(&self, other: &Self, t: f64) -> Self {
        self.mix(*other, t)
    }
}

impl FromStr for Color {
    type Err = String;

    /// Accepts hex (`#ff8800`), named colors (`white`), `rgb(r, g, b)`, `rgba(r, g, b, a)`
    /// and `hsl(h, s%, l%)`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        if t.starts_with('#') {
            return Color::try_hex(t).ok_or_else(|| format!("invalid hex color {s:?}"));
        }
        if let Some(c) = Color::named(t) {
            return Ok(c);
        }
        let lower = t.to_ascii_lowercase();
        let args = |prefix: &str| -> Option<Vec<f64>> {
            let inner = lower.strip_prefix(prefix)?.trim().strip_prefix('(')?;
            let inner = inner.strip_suffix(')')?;
            inner
                .split([',', ' ', '/'])
                .filter(|p| !p.is_empty())
                .map(|p| p.trim_end_matches('%').trim().parse::<f64>().ok())
                .collect()
        };
        if let Some(v) = args("rgba").or_else(|| args("rgb")) {
            if v.len() == 3 || v.len() == 4 {
                let c = |x: f64| x.clamp(0.0, 255.0) as u8;
                return Ok(Color::rgba(
                    c(v[0]),
                    c(v[1]),
                    c(v[2]),
                    v.get(3).copied().unwrap_or(1.0) as f32,
                ));
            }
        }
        if let Some(v) = args("hsla").or_else(|| args("hsl")) {
            if v.len() == 3 || v.len() == 4 {
                return Ok(Color::hsla(
                    v[0],
                    v[1] / 100.0,
                    v[2] / 100.0,
                    v.get(3).copied().unwrap_or(1.0),
                ));
            }
        }
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Some(c) = Color::try_hex(t) {
                return Ok(c);
            }
        }
        Err(format!("unrecognised color {s:?}"))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.to_rgba8();
        if a == 255 {
            write!(f, "#{r:02x}{g:02x}{b:02x}")
        } else {
            write!(f, "#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Str(String),
            Arr(Vec<f64>),
        }
        match Repr::deserialize(d)? {
            Repr::Str(s) => s.parse().map_err(serde::de::Error::custom),
            Repr::Arr(v) if v.len() == 3 || v.len() == 4 => {
                let c = |x: f64| x.clamp(0.0, 255.0) as u8;
                Ok(Color::rgba(
                    c(v[0]),
                    c(v[1]),
                    c(v[2]),
                    v.get(3).copied().unwrap_or(1.0) as f32,
                ))
            }
            Repr::Arr(_) => Err(serde::de::Error::custom(
                "color arrays must be [r, g, b] or [r, g, b, a]",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing() {
        assert_eq!(Color::hex("#fff"), Color::WHITE);
        assert_eq!(Color::hex("#000000"), Color::BLACK);
        let c = Color::hex("#ff000080");
        assert_eq!(c.to_rgba8(), [255, 0, 0, 128]);
        assert!(Color::try_hex("#12").is_none());
        assert!(Color::try_hex("#zzzzzz").is_none());
    }

    #[test]
    fn css_parsing() {
        assert_eq!(
            "rgb(255, 0, 0)".parse::<Color>().unwrap().to_rgba8(),
            [255, 0, 0, 255]
        );
        assert_eq!("white".parse::<Color>().unwrap(), Color::WHITE);
        let h: Color = "hsl(120, 100%, 50%)".parse().unwrap();
        assert_eq!(h.to_rgba8(), [0, 255, 0, 255]);
    }

    #[test]
    fn oklab_roundtrip() {
        let c = Color::rgb(200, 100, 50);
        let back = Color::from_oklab(c.to_oklab(), 1.0);
        let (a, b) = (c.to_rgba8(), back.to_rgba8());
        for i in 0..3 {
            assert!((a[i] as i32 - b[i] as i32).abs() <= 1, "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn mix_endpoints() {
        let a = Color::RED;
        let b = Color::BLUE;
        assert_eq!(a.mix(b, 0.0).to_rgba8(), a.to_rgba8());
        assert_eq!(a.mix(b, 1.0).to_rgba8(), b.to_rgba8());
    }

    #[test]
    fn serde_roundtrip() {
        let c: Color = serde_json::from_str("\"#336699\"").unwrap();
        assert_eq!(serde_json::to_string(&c).unwrap(), "\"#336699\"");
        let d: Color = serde_json::from_str("[51, 102, 153]").unwrap();
        assert_eq!(c, d);
    }
}
