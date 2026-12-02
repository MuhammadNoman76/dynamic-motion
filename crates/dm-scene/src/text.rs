//! Text nodes with real shaping (ligatures, kerning, complex scripts) done by the renderer.

use crate::node::{Anchor, Content, Node};
use crate::paint::{Paint, Stroke};
use dm_core::{Color, Vec2};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;

/// Horizontal text alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// Font and layout settings.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// Preferred families, first available wins. Generic names `sans-serif`, `serif` and
    /// `monospace` are understood.
    pub families: Vec<String>,
    pub weight: u16,
    pub italic: bool,
    /// Font size in pixels.
    pub size: f64,
    pub align: TextAlign,
    /// Multiple of the font size.
    pub line_height: f64,
    /// Extra pixels between glyphs.
    pub letter_spacing: f64,
    /// Wrap width in pixels.
    pub max_width: Option<f64>,
}

/// Families tried after the user's choice, in order.
pub const DEFAULT_FAMILIES: &[&str] = &[
    "Inter",
    "SF Pro Display",
    "Segoe UI",
    "Roboto",
    "Helvetica Neue",
    "Arial",
    "DejaVu Sans",
    "sans-serif",
];

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            families: DEFAULT_FAMILIES.iter().map(|s| s.to_string()).collect(),
            weight: 400,
            italic: false,
            size: 64.0,
            align: TextAlign::Center,
            line_height: 1.2,
            letter_spacing: 0.0,
            max_width: None,
        }
    }
}

/// Information about a glyph handed to per-glyph animators.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphInfo {
    /// Index of the glyph in visual order across all lines.
    pub index: usize,
    /// Total number of glyphs.
    pub count: usize,
    /// Line number.
    pub line: usize,
    /// Word number (whitespace separated).
    pub word: usize,
    /// Source character (first character of the glyph's cluster).
    pub ch: char,
}

/// Per-glyph overrides returned by a [`GlyphFn`]. Offsets are in pixels; scale and rotation
/// apply around the glyph's centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphStyle {
    pub offset: Vec2,
    pub scale: f64,
    pub rotation: f64,
    pub opacity: f64,
    pub color: Option<Color>,
}

impl Default for GlyphStyle {
    fn default() -> Self {
        GlyphStyle {
            offset: Vec2::ZERO,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            color: None,
        }
    }
}

/// A per-glyph animation function.
#[derive(Clone)]
pub struct GlyphFn(pub Arc<dyn Fn(&GlyphInfo) -> GlyphStyle + Send + Sync>);

impl fmt::Debug for GlyphFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GlyphFn(..)")
    }
}

/// A block of text.
#[derive(Clone, Debug)]
pub struct TextNode {
    pub text: String,
    pub style: TextStyle,
    pub fill: Option<Paint>,
    pub stroke: Option<Stroke>,
    /// Number of visible glyphs (typewriter); `None` shows all.
    pub reveal: Option<f64>,
    pub glyph_fn: Option<GlyphFn>,
}

/// A text node, white, 64px, centred on its position. Supports multiple lines with `\n`.
pub fn text(s: impl Into<String>) -> Node {
    let mut n = Node::new(Content::Text(Box::new(TextNode {
        text: s.into(),
        style: TextStyle::default(),
        fill: Some(Color::WHITE.into()),
        stroke: None,
        reveal: None,
        glyph_fn: None,
    })));
    n.transform.anchor = Anchor::Relative(Vec2::HALF);
    n
}
