//! The scene node and its chainable builder API.

use crate::effects::{ColorAdjust, Effect, Mask, MaskMode};
use crate::media::{Fit, MediaSize};
use crate::paint::{LineCap, LineJoin, Paint, Stroke};
use crate::shape::{Geometry, ShapeNode};
use crate::text::{GlyphFn, GlyphInfo, GlyphStyle, TextAlign, TextNode};
use crate::{AudioNode, HtmlNode, ImageNode, VideoNode};
use dm_core::{Color, Vec2};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// How a node is composited onto what is below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    /// Additive ("linear dodge") - great for light leaks and glows.
    Add,
}

/// The point of a node that sits at its `position` and around which it scales and rotates.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Anchor {
    /// The local origin. Built-in shapes, images, videos and text are already centred on
    /// their origin, so this means "centre" for them and "top-left of the canvas" for groups.
    #[default]
    Origin,
    /// Relative to the content's bounding box (`0,0` = top-left, `0.5,0.5` = centre).
    Relative(Vec2),
    /// An absolute point in local coordinates.
    Absolute(Vec2),
}

/// 2D transform of a node: `translate(position) · rotate · skew · scale · translate(-anchor)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub position: Vec2,
    pub scale: Vec2,
    /// Degrees, clockwise.
    pub rotation: f64,
    /// Degrees.
    pub skew: Vec2,
    pub anchor: Anchor,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            position: Vec2::ZERO,
            scale: Vec2::ONE,
            rotation: 0.0,
            skew: Vec2::ZERO,
            anchor: Anchor::Origin,
        }
    }
}

/// What a node draws.
#[derive(Clone, Debug)]
pub enum Content {
    Empty,
    Group(Vec<Node>),
    Shape(Box<ShapeNode>),
    Text(Box<TextNode>),
    Image(Box<ImageNode>),
    Video(Box<VideoNode>),
    /// A sound; draws nothing.
    Audio(Box<AudioNode>),
    /// A web page rendered by a headless browser.
    Html(Box<HtmlNode>),
}

/// A node in the scene tree. Every builder method consumes and returns the node so they chain:
///
/// ```
/// use dm_scene::prelude::*;
/// let n = rect(200.0, 100.0)
///     .fill(Color::hex("#6366f1"))
///     .radius(16.0)
///     .at(640.0, 360.0)
///     .rotate(15.0)
///     .opacity(0.8)
///     .shadow(Color::BLACK.with_alpha(0.4), 0.0, 12.0, 24.0);
/// ```
///
/// Transform modifiers compose: `scale` multiplies, `rotate` and `offset` add, `opacity`
/// multiplies, while `at` sets the position.
#[derive(Clone, Debug)]
pub struct Node {
    pub content: Content,
    pub transform: Transform,
    pub opacity: f64,
    pub blend: BlendMode,
    pub effects: Vec<Effect>,
    pub mask: Option<Box<Mask>>,
}

impl Default for Node {
    fn default() -> Self {
        Node::empty()
    }
}

/// A node that draws nothing.
pub fn empty() -> Node {
    Node::empty()
}

/// Group children so they can be transformed, faded, masked or blurred together.
/// Children are drawn in order (later on top).
pub fn group(children: impl IntoIterator<Item = Node>) -> Node {
    Node::new(Content::Group(
        children.into_iter().filter(|n| !n.is_empty()).collect(),
    ))
}

impl From<Option<Node>> for Node {
    fn from(n: Option<Node>) -> Self {
        n.unwrap_or_default()
    }
}

impl From<Vec<Node>> for Node {
    fn from(v: Vec<Node>) -> Self {
        group(v)
    }
}

impl FromIterator<Node> for Node {
    fn from_iter<I: IntoIterator<Item = Node>>(iter: I) -> Self {
        group(iter)
    }
}

impl Node {
    pub fn new(content: Content) -> Self {
        Node {
            content,
            transform: Transform::default(),
            opacity: 1.0,
            blend: BlendMode::Normal,
            effects: Vec::new(),
            mask: None,
        }
    }

    pub fn empty() -> Self {
        Node::new(Content::Empty)
    }

    /// True if this node can never draw anything.
    pub fn is_empty(&self) -> bool {
        match &self.content {
            Content::Empty => true,
            Content::Group(c) => c.is_empty(),
            _ => false,
        }
    }

    /// Children if this is a group.
    pub fn children(&self) -> &[Node] {
        match &self.content {
            Content::Group(c) => c,
            _ => &[],
        }
    }

    /// Append a child, turning this node into a group if needed.
    pub fn child(mut self, child: Node) -> Self {
        if child.is_empty() {
            return self;
        }
        match &mut self.content {
            Content::Group(c) => {
                c.push(child);
                self
            }
            Content::Empty => {
                self.content = Content::Group(vec![child]);
                self
            }
            _ => group([self, child]),
        }
    }

    // ---------------------------------------------------------------- transform

    /// Place the node's anchor at `(x, y)`.
    pub fn at(mut self, x: f64, y: f64) -> Self {
        self.transform.position = Vec2::new(x, y);
        self
    }

    /// Place the node's anchor at `p`.
    pub fn pos(mut self, p: Vec2) -> Self {
        self.transform.position = p;
        self
    }

    pub fn x(mut self, x: f64) -> Self {
        self.transform.position.x = x;
        self
    }

    pub fn y(mut self, y: f64) -> Self {
        self.transform.position.y = y;
        self
    }

    /// Move by `(dx, dy)` relative to the current position.
    pub fn offset(mut self, dx: f64, dy: f64) -> Self {
        self.transform.position += Vec2::new(dx, dy);
        self
    }

    /// Uniform scale (multiplies the current scale).
    pub fn scale(mut self, s: f64) -> Self {
        self.transform.scale *= s;
        self
    }

    /// Non-uniform scale (multiplies the current scale).
    pub fn scale_xy(mut self, sx: f64, sy: f64) -> Self {
        self.transform.scale = self.transform.scale.mul_v(Vec2::new(sx, sy));
        self
    }

    /// Rotate clockwise by `degrees` (adds to the current rotation).
    pub fn rotate(mut self, degrees: f64) -> Self {
        self.transform.rotation += degrees;
        self
    }

    /// Skew in degrees along x and y.
    pub fn skew(mut self, x_deg: f64, y_deg: f64) -> Self {
        self.transform.skew = Vec2::new(x_deg, y_deg);
        self
    }

    /// Anchor relative to the content bounds (`0.5, 0.5` = centre, `0, 0` = top-left).
    pub fn anchor(mut self, ax: f64, ay: f64) -> Self {
        self.transform.anchor = Anchor::Relative(Vec2::new(ax, ay));
        self
    }

    /// Anchor at an absolute local point (useful for groups: rotate around `(x, y)`).
    pub fn pivot(mut self, x: f64, y: f64) -> Self {
        self.transform.anchor = Anchor::Absolute(Vec2::new(x, y));
        self
    }

    // ---------------------------------------------------------------- compositing

    /// Multiply the opacity.
    pub fn opacity(mut self, o: f64) -> Self {
        self.opacity *= o.clamp(0.0, 1.0);
        self
    }

    pub fn blend(mut self, mode: BlendMode) -> Self {
        self.blend = mode;
        self
    }

    /// Hide the node entirely when `false`.
    pub fn visible(self, visible: bool) -> Self {
        if visible { self } else { Node::empty() }
    }

    pub fn effect(mut self, e: Effect) -> Self {
        self.effects.push(e);
        self
    }

    /// Gaussian blur with the given radius (≈ standard deviation) in local pixels.
    pub fn blur(self, radius: f64) -> Self {
        if radius <= 0.01 {
            return self;
        }
        self.effect(Effect::Blur(radius))
    }

    /// Drop shadow below the node.
    pub fn shadow(self, color: Color, dx: f64, dy: f64, blur: f64) -> Self {
        self.effect(Effect::DropShadow {
            color,
            offset: Vec2::new(dx, dy),
            blur,
        })
    }

    /// Soft outer glow.
    pub fn glow(self, color: Color, radius: f64, strength: f64) -> Self {
        self.effect(Effect::Glow {
            color,
            radius,
            strength,
        })
    }

    /// Apply color adjustments.
    pub fn adjust(self, a: ColorAdjust) -> Self {
        self.effect(Effect::Adjust(a))
    }

    pub fn brightness(self, v: f64) -> Self {
        self.adjust(ColorAdjust {
            brightness: v,
            ..Default::default()
        })
    }

    pub fn contrast(self, v: f64) -> Self {
        self.adjust(ColorAdjust {
            contrast: v,
            ..Default::default()
        })
    }

    pub fn saturate(self, v: f64) -> Self {
        self.adjust(ColorAdjust {
            saturation: v,
            ..Default::default()
        })
    }

    pub fn hue_rotate(self, degrees: f64) -> Self {
        self.adjust(ColorAdjust {
            hue: degrees,
            ..Default::default()
        })
    }

    pub fn grayscale(self, amount: f64) -> Self {
        self.adjust(ColorAdjust {
            saturation: 1.0 - amount.clamp(0.0, 1.0),
            ..Default::default()
        })
    }

    pub fn invert(self, amount: f64) -> Self {
        self.adjust(ColorAdjust {
            invert: amount,
            ..Default::default()
        })
    }

    /// Show this node only where `mask` is opaque. The mask lives in the same coordinate
    /// space as this node's position (its parent space), so the node can move behind a
    /// static mask - the classic "text slides up from behind a line" reveal.
    pub fn mask(self, mask: Node) -> Self {
        self.mask_with(mask, MaskMode::Alpha)
    }

    /// Show this node only where `mask` is transparent.
    pub fn mask_inverted(self, mask: Node) -> Self {
        self.mask_with(mask, MaskMode::InvertedAlpha)
    }

    /// Use the brightness of `mask` as the mask.
    pub fn mask_luma(self, mask: Node) -> Self {
        self.mask_with(mask, MaskMode::Luminance)
    }

    pub fn mask_with(mut self, mask: Node, mode: MaskMode) -> Self {
        self.mask = Some(Box::new(Mask { node: mask, mode }));
        self
    }

    // ---------------------------------------------------------------- shape & text paint

    /// Fill paint for shapes and text.
    pub fn fill(mut self, paint: impl Into<Paint>) -> Self {
        let p = paint.into();
        match &mut self.content {
            Content::Shape(s) => s.fill = Some(p),
            Content::Text(t) => t.fill = Some(p),
            _ => {}
        }
        self
    }

    /// Remove the fill (outline only).
    pub fn no_fill(mut self) -> Self {
        match &mut self.content {
            Content::Shape(s) => s.fill = None,
            Content::Text(t) => t.fill = None,
            _ => {}
        }
        self
    }

    /// Stroke (outline) for shapes and text.
    pub fn stroke(mut self, paint: impl Into<Paint>, width: f64) -> Self {
        let s = Stroke::new(paint.into(), width);
        match &mut self.content {
            Content::Shape(sh) => sh.stroke = Some(s),
            Content::Text(t) => t.stroke = Some(s),
            _ => {}
        }
        self
    }

    fn stroke_mut(&mut self) -> Option<&mut Stroke> {
        match &mut self.content {
            Content::Shape(s) => s.stroke.as_mut(),
            Content::Text(t) => t.stroke.as_mut(),
            _ => None,
        }
    }

    pub fn stroke_width(mut self, w: f64) -> Self {
        if let Some(s) = self.stroke_mut() {
            s.width = w;
        }
        self
    }

    pub fn line_cap(mut self, cap: LineCap) -> Self {
        if let Some(s) = self.stroke_mut() {
            s.cap = cap;
        }
        self
    }

    pub fn line_join(mut self, join: LineJoin) -> Self {
        if let Some(s) = self.stroke_mut() {
            s.join = join;
        }
        self
    }

    /// Dashed stroke: alternating on/off lengths and a phase offset.
    pub fn dash(mut self, pattern: &[f64], offset: f64) -> Self {
        if let Some(s) = self.stroke_mut() {
            s.dash = Some((pattern.to_vec(), offset));
        }
        self
    }

    /// Only draw the part of the path between `start` and `end` (0..1 of its length).
    /// Animate `end` from 0 to 1 for a "draw on" effect.
    pub fn trim(mut self, start: f64, end: f64) -> Self {
        if let Content::Shape(s) = &mut self.content {
            s.trim.start = start;
            s.trim.end = end;
        }
        self
    }

    /// Shift the trimmed window along the path (wraps around closed paths).
    pub fn trim_offset(mut self, offset: f64) -> Self {
        if let Content::Shape(s) = &mut self.content {
            s.trim.offset = offset;
        }
        self
    }

    /// Corner radius for rectangles, images and videos.
    pub fn radius(mut self, r: f64) -> Self {
        match &mut self.content {
            Content::Shape(s) => {
                if let Geometry::Rect { radius, .. } = &mut s.geometry {
                    *radius = r;
                }
            }
            Content::Image(i) => i.radius = r,
            Content::Video(v) => v.radius = r,
            Content::Html(h) => h.radius = r,
            _ => {}
        }
        self
    }

    // ---------------------------------------------------------------- text

    fn text_mut(&mut self) -> Option<&mut TextNode> {
        match &mut self.content {
            Content::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Font family. Falls back through the default family list when unavailable.
    pub fn font(mut self, family: &str) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.families.insert(0, family.to_string());
        }
        self
    }

    pub fn font_size(mut self, px: f64) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.size = px;
        }
        self
    }

    /// Font weight, 100 (thin) to 900 (black).
    pub fn weight(mut self, w: u16) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.weight = w;
        }
        self
    }

    pub fn bold(self) -> Self {
        self.weight(700)
    }

    pub fn italic(mut self) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.italic = true;
        }
        self
    }

    /// Horizontal alignment. Also anchors the text block on the matching edge; call
    /// [`Node::anchor`] afterwards to override.
    pub fn align(mut self, align: TextAlign) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.align = align;
            let ax = match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => 0.5,
                TextAlign::Right => 1.0,
            };
            self.transform.anchor = Anchor::Relative(Vec2::new(ax, 0.5));
        }
        self
    }

    /// Line height as a multiple of the font size.
    pub fn line_height(mut self, m: f64) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.line_height = m;
        }
        self
    }

    /// Extra spacing between letters in pixels (tracking).
    pub fn letter_spacing(mut self, px: f64) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.letter_spacing = px;
        }
        self
    }

    /// Wrap lines longer than `px`.
    pub fn max_width(mut self, px: f64) -> Self {
        if let Some(t) = self.text_mut() {
            t.style.max_width = Some(px);
        }
        self
    }

    /// Typewriter reveal: show only the first `glyphs` glyphs (fractional values fade the
    /// next glyph in).
    pub fn reveal(mut self, glyphs: f64) -> Self {
        if let Some(t) = self.text_mut() {
            t.reveal = Some(glyphs);
        }
        self
    }

    /// Per-glyph animation: offset, scale, rotate and fade every glyph individually.
    ///
    /// ```
    /// use dm_scene::prelude::*;
    /// let frame = 12.0;
    /// let title = text("STAGGER").per_glyph(move |g: &GlyphInfo| {
    ///     let t = clamp01((frame - g.index as f64 * 2.0) / 10.0);
    ///     GlyphStyle::default().offset(0.0, (1.0 - t) * 40.0).opacity(t)
    /// });
    /// ```
    pub fn per_glyph(
        mut self,
        f: impl Fn(&GlyphInfo) -> GlyphStyle + Send + Sync + 'static,
    ) -> Self {
        if let Some(t) = self.text_mut() {
            t.glyph_fn = Some(GlyphFn(Arc::new(f)));
        }
        self
    }

    // ---------------------------------------------------------------- media

    /// Exact box size for images and videos (content is fitted with [`Node::fit`]) and
    /// the viewport of HTML layers.
    pub fn size(mut self, w: f64, h: f64) -> Self {
        let s = MediaSize::Exact(Vec2::new(w, h));
        match &mut self.content {
            Content::Image(i) => i.size = s,
            Content::Video(v) => v.size = s,
            Content::Html(html) => {
                html.width = w;
                html.height = h;
            }
            _ => {}
        }
        self
    }

    /// Width for images and videos; height follows the aspect ratio.
    pub fn width(mut self, w: f64) -> Self {
        match &mut self.content {
            Content::Image(i) => i.size = MediaSize::Width(w),
            Content::Video(v) => v.size = MediaSize::Width(w),
            _ => {}
        }
        self
    }

    /// Height for images and videos; width follows the aspect ratio.
    pub fn height(mut self, h: f64) -> Self {
        match &mut self.content {
            Content::Image(i) => i.size = MediaSize::Height(h),
            Content::Video(v) => v.size = MediaSize::Height(h),
            _ => {}
        }
        self
    }

    pub fn fit(mut self, fit: Fit) -> Self {
        match &mut self.content {
            Content::Image(i) => i.fit = fit,
            Content::Video(v) => v.fit = fit,
            _ => {}
        }
        self
    }

    // ---------------------------------------------------------------- sound

    /// Linear gain for sounds and for the soundtrack of video clips (`1` = unchanged).
    /// Pass a value that changes with the frame for fades, ducking and swells.
    pub fn volume(mut self, v: f64) -> Self {
        let v = v.max(0.0);
        match &mut self.content {
            Content::Audio(a) => a.volume = v,
            Content::Video(c) => c.volume = v,
            _ => {}
        }
        self
    }

    /// Silence a sound or a video clip's soundtrack.
    pub fn muted(self) -> Self {
        self.volume(0.0)
    }

    // ---------------------------------------------------------------- html

    /// Extra CSS for an HTML layer.
    pub fn css(mut self, css: impl AsRef<str>) -> Self {
        if let Content::Html(h) = &mut self.content {
            h.css = Some(css.as_ref().into());
        }
        self
    }

    /// Extra `<head>` markup for an HTML layer: web fonts, stylesheets, scripts.
    pub fn head(mut self, head: impl AsRef<str>) -> Self {
        if let Content::Html(h) = &mut self.content {
            h.head = Some(head.as_ref().into());
        }
        self
    }

    /// Tell an HTML layer whether its picture changes over time. `false` captures the page
    /// once and reuses it for every frame (fast); `true` captures every frame. Without
    /// this the renderer looks for running animations and scripts and decides itself.
    pub fn animated(mut self, animated: bool) -> Self {
        if let Content::Html(h) = &mut self.content {
            h.animated = Some(animated);
        }
        self
    }

    /// JSON made available to an HTML layer as `window.dmotion.props`.
    pub fn html_props(mut self, props: &impl serde::Serialize) -> Self {
        if let Content::Html(h) = &mut self.content {
            h.props = serde_json::to_string(props).ok().map(Into::into);
        }
        self
    }
}

impl GlyphStyle {
    pub fn offset(mut self, dx: f64, dy: f64) -> Self {
        self.offset = Vec2::new(dx, dy);
        self
    }
    pub fn scale(mut self, s: f64) -> Self {
        self.scale = s;
        self
    }
    pub fn rotate(mut self, deg: f64) -> Self {
        self.rotation = deg;
        self
    }
    pub fn opacity(mut self, o: f64) -> Self {
        self.opacity = o;
        self
    }
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::*;

    #[test]
    fn group_skips_empty() {
        let g = group([empty(), rect(1.0, 1.0), Node::from(None)]);
        assert_eq!(g.children().len(), 1);
    }

    #[test]
    fn transforms_compose() {
        let n = rect(10.0, 10.0)
            .scale(2.0)
            .scale(3.0)
            .rotate(10.0)
            .rotate(5.0);
        assert_eq!(n.transform.scale, Vec2::splat(6.0));
        assert_eq!(n.transform.rotation, 15.0);
    }

    #[test]
    fn collect_into_group() {
        let g: Node = (0..5).map(|i| circle(i as f64 + 1.0)).collect();
        assert_eq!(g.children().len(), 5);
    }
}
