//! Layer effects and masks.

use crate::node::Node;
use dm_core::{Color, Vec2};
use serde::{Deserialize, Serialize};

/// Color adjustments. The default is the identity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorAdjust {
    /// Multiplier, `1` = unchanged.
    pub brightness: f64,
    /// Multiplier around mid-grey, `1` = unchanged.
    pub contrast: f64,
    /// `0` = greyscale, `1` = unchanged, `>1` = boosted.
    pub saturation: f64,
    /// Hue rotation in degrees.
    pub hue: f64,
    /// `0..=1`.
    pub invert: f64,
}

impl Default for ColorAdjust {
    fn default() -> Self {
        ColorAdjust {
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            hue: 0.0,
            invert: 0.0,
        }
    }
}

impl ColorAdjust {
    pub fn is_identity(&self) -> bool {
        *self == ColorAdjust::default()
    }
}

/// A post-processing effect applied to a node (and all of its children).
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Gaussian blur radius in local pixels.
    Blur(f64),
    DropShadow {
        color: Color,
        offset: Vec2,
        blur: f64,
    },
    Glow {
        color: Color,
        radius: f64,
        /// `1` = normal, `>1` = more intense.
        strength: f64,
    },
    Adjust(ColorAdjust),
}

impl Effect {
    /// How far (in local pixels) the effect can extend beyond the content.
    pub fn padding(&self) -> f64 {
        match self {
            Effect::Blur(r) => r.abs() * 3.0,
            Effect::DropShadow { offset, blur, .. } => blur.abs() * 3.0 + offset.length(),
            Effect::Glow { radius, .. } => radius.abs() * 3.0,
            Effect::Adjust(_) => 0.0,
        }
    }
}

/// How a mask's pixels are interpreted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaskMode {
    #[default]
    Alpha,
    InvertedAlpha,
    Luminance,
    InvertedLuminance,
}

impl MaskMode {
    pub fn is_inverted(self) -> bool {
        matches!(self, MaskMode::InvertedAlpha | MaskMode::InvertedLuminance)
    }
}

/// A track matte.
#[derive(Clone, Debug)]
pub struct Mask {
    pub node: Node,
    pub mode: MaskMode,
}
