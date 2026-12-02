//! The JSON wire format for scenes.
//!
//! A scene is plain data, so anything that can print JSON can drive the renderer. The
//! React SDK does exactly that: it evaluates components for a frame and sends the resulting
//! tree here. Every node is an object with a `type`, the shared transform and compositing
//! keys, and the keys of its type:
//!
//! ```
//! let node = dm_scene::wire::parse(r##"{
//!     "type": "group",
//!     "children": [
//!         { "type": "rect", "x": 960, "y": 540, "width": 1920, "height": 1080, "fill": "#0f172a" },
//!         { "type": "text", "text": "Hello", "x": 960, "y": 540, "fontSize": 120, "fontWeight": 800,
//!           "effects": [{ "type": "shadow", "color": "#00000080", "y": 8, "blur": 24 }] }
//!     ]
//! }"##).unwrap();
//! assert_eq!(node.children().len(), 2);
//! ```
//!
//! | keys | meaning |
//! |------|---------|
//! | `x`, `y`, `scale` (number or `[x, y]`), `scaleX`, `scaleY`, `rotation`, `skewX`, `skewY` | transform |
//! | `anchor` `[0.5, 0.5]` (relative to the content box), `pivot` `[x, y]` (absolute) | transform origin |
//! | `opacity`, `blend`, `effects`, `mask` `{node, mode}` | compositing |
//! | `fill`, `stroke` `{paint, width, cap, join, miterLimit, dash, dashOffset}`, `trimStart`, `trimEnd`, `trimOffset` | shapes and text |
//!
//! Types: `group`, `rect`, `circle`, `ellipse`, `line`, `polygon`, `polyline`,
//! `regularPolygon`, `star`, `arc`, `path`, `text`, `image`, `video`, `audio`, `html`.

use crate::build::*;
use crate::effects::{ColorAdjust, Effect, MaskMode};
use crate::media::{Fit, HtmlSource};
use crate::node::{BlendMode, Content, Node};
use crate::paint::{LineCap, LineJoin, Paint, Stroke};
use crate::text::{GlyphFn, GlyphInfo, GlyphStyle, TextAlign};
use dm_core::{Color, Vec2};
use serde::{Deserialize, Deserializer};
use std::sync::Arc;

/// Distinguishes a key that is absent (`None`) from one that is `null` (`Some(None)`).
fn nullable<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

fn one() -> f64 {
    1.0
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Scale {
    Uniform(f64),
    Xy(Vec2),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Families {
    One(String),
    Many(Vec<String>),
}

/// `points` is a vertex list for polygons and a tip count for stars.
#[derive(Deserialize)]
#[serde(untagged)]
enum Points {
    Count(f64),
    List(Vec<Vec2>),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum WireEffect {
    Blur {
        radius: f64,
    },
    #[serde(alias = "dropShadow")]
    Shadow {
        #[serde(default = "shadow_color")]
        color: Color,
        #[serde(default)]
        x: f64,
        #[serde(default)]
        y: f64,
        #[serde(default)]
        blur: f64,
    },
    Glow {
        color: Color,
        radius: f64,
        #[serde(default = "one")]
        strength: f64,
    },
    Adjust(ColorAdjust),
}

fn shadow_color() -> Color {
    Color::BLACK.with_alpha(0.5)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireStroke {
    #[serde(alias = "color")]
    paint: Paint,
    #[serde(default = "one")]
    width: f64,
    #[serde(default)]
    cap: Option<LineCap>,
    #[serde(default)]
    join: Option<LineJoin>,
    #[serde(default)]
    miter_limit: Option<f64>,
    #[serde(default)]
    dash: Option<Vec<f64>>,
    #[serde(default)]
    dash_offset: f64,
}

impl From<WireStroke> for Stroke {
    fn from(w: WireStroke) -> Stroke {
        let mut s = Stroke::new(w.paint, w.width);
        if let Some(c) = w.cap {
            s.cap = c;
        }
        if let Some(j) = w.join {
            s.join = j;
        }
        if let Some(m) = w.miter_limit {
            s.miter_limit = m;
        }
        s.dash = w.dash.filter(|d| !d.is_empty()).map(|d| (d, w.dash_offset));
        s
    }
}

#[derive(Deserialize)]
struct WireMask {
    node: WireNode,
    #[serde(default)]
    mode: MaskMode,
}

/// Per-glyph overrides, indexed by glyph in reading order.
#[derive(Deserialize, Clone, Copy)]
#[serde(default)]
struct WireGlyph {
    x: f64,
    y: f64,
    scale: f64,
    rotation: f64,
    opacity: f64,
    color: Option<Color>,
}

impl Default for WireGlyph {
    fn default() -> Self {
        WireGlyph {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            color: None,
        }
    }
}

/// A scene node as it appears on the wire. Convert it with [`WireNode::into_node`].
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WireNode {
    #[serde(rename = "type")]
    kind: String,

    // Transform and compositing.
    x: f64,
    y: f64,
    scale: Option<Scale>,
    scale_x: Option<f64>,
    scale_y: Option<f64>,
    rotation: f64,
    skew_x: f64,
    skew_y: f64,
    anchor: Option<Vec2>,
    pivot: Option<Vec2>,
    opacity: Option<f64>,
    blend: Option<BlendMode>,
    effects: Vec<WireEffect>,
    mask: Option<Box<WireMask>>,
    children: Vec<WireNode>,

    // Geometry.
    width: Option<f64>,
    height: Option<f64>,
    radius: Option<f64>,
    points: Option<Points>,
    sides: Option<f64>,
    inner_radius: Option<f64>,
    outer_radius: Option<f64>,
    start_angle: Option<f64>,
    sweep: Option<f64>,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    d: Option<String>,

    // Paint.
    #[serde(deserialize_with = "nullable")]
    fill: Option<Option<Paint>>,
    #[serde(deserialize_with = "nullable")]
    stroke: Option<Option<WireStroke>>,
    trim_start: Option<f64>,
    trim_end: Option<f64>,
    trim_offset: Option<f64>,

    // Text.
    text: Option<String>,
    font_family: Option<Families>,
    font_size: Option<f64>,
    font_weight: Option<f64>,
    italic: Option<bool>,
    align: Option<TextAlign>,
    line_height: Option<f64>,
    letter_spacing: Option<f64>,
    max_width: Option<f64>,
    reveal: Option<f64>,
    glyphs: Option<Vec<WireGlyph>>,

    // Media.
    src: Option<String>,
    fit: Option<Fit>,
    time: Option<f64>,
    volume: Option<f64>,
    playback_rate: Option<f64>,

    // HTML.
    html: Option<String>,
    url: Option<String>,
    css: Option<String>,
    head: Option<String>,
    frame: Option<f64>,
    fps: Option<f64>,
    duration: Option<f64>,
    animated: Option<bool>,
    props: Option<serde_json::Value>,
    sound: Option<bool>,
}

/// Parse a scene from JSON text.
pub fn parse(json: &str) -> anyhow::Result<Node> {
    let wire: WireNode = serde_json::from_str(json)?;
    wire.into_node().map_err(anyhow::Error::msg)
}

/// Convert a scene that is already a JSON value.
pub fn from_value(value: serde_json::Value) -> anyhow::Result<Node> {
    let wire: WireNode = serde_json::from_value(value)?;
    wire.into_node().map_err(anyhow::Error::msg)
}

impl WireNode {
    /// Build the scene node. Fails on unknown node types and invalid path data.
    pub fn into_node(mut self) -> Result<Node, String> {
        let children = std::mem::take(&mut self.children);
        let need = |v: Option<f64>, key: &str, kind: &str| {
            v.ok_or_else(|| format!("`{kind}` node needs `{key}`"))
        };
        let kind = self.kind.as_str();
        let mut node = match kind {
            "group" | "" if kind == "group" || !children.is_empty() => group(
                children
                    .into_iter()
                    .map(WireNode::into_node)
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            "empty" => return Ok(Node::empty()),
            "rect" => rect(
                need(self.width, "width", kind)?,
                need(self.height, "height", kind)?,
            )
            .radius(self.radius.unwrap_or(0.0)),
            "circle" => circle(need(self.radius, "radius", kind)?),
            "ellipse" => ellipse(
                need(self.width, "width", kind)?,
                need(self.height, "height", kind)?,
            ),
            "line" => line(self.x1, self.y1, self.x2, self.y2),
            "polygon" | "polyline" => {
                let pts = match self.points.take() {
                    Some(Points::List(p)) => p,
                    _ => return Err(format!("`{kind}` node needs a `points` list")),
                };
                if kind == "polygon" {
                    polygon(pts)
                } else {
                    polyline(pts)
                }
            }
            "regularPolygon" => regular_polygon(
                need(self.sides, "sides", kind)?.round().max(3.0) as u32,
                need(self.radius, "radius", kind)?,
            ),
            "star" => {
                let tips = match self.points.take() {
                    Some(Points::Count(n)) => n.round().max(2.0) as u32,
                    _ => 5,
                };
                let outer = need(self.outer_radius.or(self.radius), "outerRadius", kind)?;
                star(tips, self.inner_radius.unwrap_or(outer * 0.5), outer)
            }
            "arc" => arc(
                need(self.radius, "radius", kind)?,
                self.start_angle.unwrap_or(0.0),
                self.sweep.unwrap_or(360.0),
            ),
            "path" => {
                let d = self.d.take().ok_or("`path` node needs `d`")?;
                try_path(&d).map_err(|e| format!("invalid path data: {e}"))?
            }
            "text" => self.text_node(),
            "image" => {
                let src = self.src.take().ok_or("`image` node needs `src`")?;
                self.sized(image(src))
            }
            "video" => {
                let src = self.src.take().ok_or("`video` node needs `src`")?;
                let mut n = self.sized(video(src, self.time.unwrap_or(0.0)));
                if let Content::Video(v) = &mut n.content {
                    v.volume = self.volume.unwrap_or(1.0).max(0.0);
                    v.playback_rate = self.playback_rate.unwrap_or(1.0);
                }
                n
            }
            "audio" => {
                let src = self.src.take().ok_or("`audio` node needs `src`")?;
                let mut n = audio(src, self.time.unwrap_or(0.0));
                if let Content::Audio(a) = &mut n.content {
                    a.volume = self.volume.unwrap_or(1.0).max(0.0);
                    a.playback_rate = self.playback_rate.unwrap_or(1.0);
                }
                n
            }
            "html" => self.html_node()?,
            other => return Err(format!("unknown node type {other:?}")),
        };

        // Paint.
        match self.fill.take() {
            Some(Some(p)) => node = node.fill(p),
            Some(None) => node = node.no_fill(),
            None => {}
        }
        if let Some(stroke) = self.stroke.take() {
            let stroke = stroke.map(Stroke::from);
            match &mut node.content {
                Content::Shape(s) => s.stroke = stroke,
                Content::Text(t) => t.stroke = stroke,
                _ => {}
            }
        }
        if self.trim_start.is_some() || self.trim_end.is_some() {
            node = node.trim(self.trim_start.unwrap_or(0.0), self.trim_end.unwrap_or(1.0));
        }
        if let Some(o) = self.trim_offset {
            node = node.trim_offset(o);
        }

        // Transform.
        let t = &mut node.transform;
        t.position = Vec2::new(self.x, self.y);
        t.scale = match self.scale {
            Some(Scale::Uniform(s)) => Vec2::splat(s),
            Some(Scale::Xy(v)) => v,
            None => Vec2::ONE,
        };
        t.scale.x *= self.scale_x.unwrap_or(1.0);
        t.scale.y *= self.scale_y.unwrap_or(1.0);
        t.rotation = self.rotation;
        t.skew = Vec2::new(self.skew_x, self.skew_y);
        if let Some(a) = self.anchor {
            node = node.anchor(a.x, a.y);
        }
        if let Some(p) = self.pivot {
            node = node.pivot(p.x, p.y);
        }

        // Compositing.
        if let Some(o) = self.opacity {
            node.opacity = o.clamp(0.0, 1.0);
        }
        if let Some(b) = self.blend {
            node.blend = b;
        }
        for e in self.effects {
            node = match e {
                WireEffect::Blur { radius } => node.blur(radius),
                WireEffect::Shadow { color, x, y, blur } => node.shadow(color, x, y, blur),
                WireEffect::Glow {
                    color,
                    radius,
                    strength,
                } => node.glow(color, radius, strength),
                WireEffect::Adjust(a) if a.is_identity() => node,
                WireEffect::Adjust(a) => node.effect(Effect::Adjust(a)),
            };
        }
        if let Some(m) = self.mask {
            let WireMask { node: mask, mode } = *m;
            node = node.mask_with(mask.into_node()?, mode);
        }
        Ok(node)
    }

    fn sized(&self, n: Node) -> Node {
        let n = match (self.width, self.height) {
            (Some(w), Some(h)) => n.size(w, h),
            (Some(w), None) => n.width(w),
            (None, Some(h)) => n.height(h),
            (None, None) => n,
        };
        let n = match self.fit {
            Some(f) => n.fit(f),
            None => n,
        };
        n.radius(self.radius.unwrap_or(0.0))
    }

    fn text_node(&mut self) -> Node {
        let mut n = text(self.text.take().unwrap_or_default());
        // Alignment also moves the anchor to the matching edge, so apply it first and let
        // an explicit `anchor` win later.
        if let Some(a) = self.align {
            n = n.align(a);
        }
        if let Content::Text(t) = &mut n.content {
            let s = &mut t.style;
            match self.font_family.take() {
                Some(Families::One(f)) => s.families.insert(0, f),
                Some(Families::Many(list)) => {
                    for (i, f) in list.into_iter().enumerate() {
                        s.families.insert(i, f);
                    }
                }
                None => {}
            }
            if let Some(v) = self.font_size {
                s.size = v;
            }
            if let Some(v) = self.font_weight {
                s.weight = v.round().clamp(1.0, 1000.0) as u16;
            }
            if let Some(v) = self.italic {
                s.italic = v;
            }
            if let Some(v) = self.line_height {
                s.line_height = v;
            }
            if let Some(v) = self.letter_spacing {
                s.letter_spacing = v;
            }
            s.max_width = self.max_width.filter(|w| *w > 0.0);
            t.reveal = self.reveal;
            if let Some(glyphs) = self.glyphs.take().filter(|g| !g.is_empty()) {
                let glyphs: Arc<[WireGlyph]> = glyphs.into();
                t.glyph_fn = Some(GlyphFn(Arc::new(move |g: &GlyphInfo| {
                    match glyphs.get(g.index) {
                        Some(w) => GlyphStyle {
                            offset: Vec2::new(w.x, w.y),
                            scale: w.scale,
                            rotation: w.rotation,
                            opacity: w.opacity,
                            color: w.color,
                        },
                        None => GlyphStyle::default(),
                    }
                })));
            }
        }
        n
    }

    fn html_node(&mut self) -> Result<Node, String> {
        let (w, h) = match (self.width, self.height) {
            (Some(w), Some(h)) if w >= 1.0 && h >= 1.0 => (w, h),
            _ => return Err("`html` node needs `width` and `height`".into()),
        };
        let mut n = match (self.html.take(), self.url.take()) {
            (Some(markup), _) => html(markup, w, h),
            (None, Some(url)) => html_url(url, w, h),
            (None, None) => return Err("`html` node needs `html` or `url`".into()),
        };
        if let Content::Html(node) = &mut n.content {
            debug_assert!(matches!(
                node.source,
                HtmlSource::Inline(_) | HtmlSource::Url(_)
            ));
            node.css = self.css.take().map(Into::into);
            node.head = self.head.take().map(Into::into);
            node.frame = self.frame.unwrap_or(0.0);
            node.fps = self.fps.unwrap_or(30.0);
            node.duration = self.duration.unwrap_or(1.0);
            node.animated = self.animated;
            node.props = self.props.take().map(|p| p.to_string().into());
            node.radius = self.radius.unwrap_or(0.0);
            node.sound = self.sound.unwrap_or(false);
        }
        Ok(n)
    }
}

impl TryFrom<WireNode> for Node {
    type Error = String;

    fn try_from(w: WireNode) -> Result<Node, String> {
        w.into_node()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::Anchor;
    use crate::shape::Geometry;
    use serde_json::json;

    fn node(v: serde_json::Value) -> Node {
        from_value(v).expect("valid wire node")
    }

    #[test]
    fn transform_and_compositing() {
        let n = node(json!({
            "type": "rect", "width": 100, "height": 50, "radius": 8,
            "x": 10, "y": 20, "scale": [2, 3], "scaleX": 0.5, "rotation": 45, "skewX": 5,
            "opacity": 0.5, "blend": "screen", "pivot": [4, 6],
            "effects": [
                { "type": "blur", "radius": 4 },
                { "type": "shadow", "color": "#000000", "y": 8, "blur": 12 },
                { "type": "adjust", "saturation": 0 }
            ]
        }));
        assert_eq!(n.transform.position, Vec2::new(10.0, 20.0));
        assert_eq!(n.transform.scale, Vec2::new(1.0, 3.0));
        assert_eq!(n.transform.rotation, 45.0);
        assert_eq!(n.transform.anchor, Anchor::Absolute(Vec2::new(4.0, 6.0)));
        assert_eq!(n.opacity, 0.5);
        assert_eq!(n.blend, BlendMode::Screen);
        assert_eq!(n.effects.len(), 3);
        match &n.content {
            Content::Shape(s) => assert_eq!(
                s.geometry,
                Geometry::Rect {
                    width: 100.0,
                    height: 50.0,
                    radius: 8.0
                }
            ),
            other => panic!("unexpected content {other:?}"),
        }
    }

    #[test]
    fn fill_null_differs_from_absent() {
        let shape = |n: &Node| match &n.content {
            Content::Shape(s) => (s.fill.is_some(), s.stroke.is_some()),
            _ => unreachable!(),
        };
        assert_eq!(
            shape(&node(json!({"type": "circle", "radius": 5}))),
            (true, false)
        );
        assert_eq!(
            shape(&node(json!({"type": "circle", "radius": 5, "fill": null,
                "stroke": {"paint": "#fff", "width": 2, "dash": [4, 2], "cap": "butt"}}))),
            (false, true)
        );
        // Lines are stroked by default; `stroke: null` removes it.
        assert_eq!(
            shape(&node(json!({"type": "line", "x2": 5}))),
            (false, true)
        );
        assert_eq!(
            shape(&node(json!({"type": "line", "x2": 5, "stroke": null}))),
            (false, false)
        );
    }

    #[test]
    fn gradients_and_trim() {
        let n = node(json!({
            "type": "arc", "radius": 100, "sweep": 270, "trimEnd": 0.5,
            "stroke": {"paint": {"linear": {"angle": 90, "colors": ["#f00", "#00f"]}}, "width": 12}
        }));
        match &n.content {
            Content::Shape(s) => {
                assert_eq!(s.trim.end, 0.5);
                assert!(matches!(
                    s.stroke.as_ref().unwrap().paint,
                    Paint::Linear { .. }
                ));
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn text_with_glyphs() {
        let n = node(json!({
            "type": "text", "text": "Hi", "fontFamily": ["Inter", "Arial"], "fontSize": 80,
            "fontWeight": 700, "align": "left", "maxWidth": 400, "letterSpacing": 2,
            "glyphs": [{"y": -10}, {"opacity": 0.5, "color": "#ff0000"}]
        }));
        let Content::Text(t) = &n.content else {
            unreachable!()
        };
        assert_eq!(&t.style.families[..2], ["Inter", "Arial"]);
        assert_eq!((t.style.size, t.style.weight), (80.0, 700));
        assert_eq!(t.style.max_width, Some(400.0));
        assert_eq!(n.transform.anchor, Anchor::Relative(Vec2::new(0.0, 0.5)));
        let f = t.glyph_fn.as_ref().expect("glyph fn");
        let info = |index| GlyphInfo {
            index,
            count: 2,
            line: 0,
            word: 0,
            ch: 'x',
        };
        assert_eq!((f.0)(&info(0)).offset, Vec2::new(0.0, -10.0));
        assert_eq!((f.0)(&info(1)).opacity, 0.5);
        assert_eq!((f.0)(&info(7)), GlyphStyle::default());
    }

    #[test]
    fn media_and_masks() {
        let n = node(json!({
            "type": "group",
            "mask": { "node": { "type": "circle", "radius": 50 }, "mode": "invertedAlpha" },
            "children": [
                { "type": "image", "src": "a.png", "width": 200, "fit": "cover", "radius": 12 },
                { "type": "video", "src": "b.mp4", "time": 1.5, "volume": 0.25, "playbackRate": 2 },
                { "type": "audio", "src": "c.mp3", "time": 3, "volume": 0.8 },
                { "type": "html", "html": "<b>x</b>", "css": "b{color:red}", "width": 640,
                  "height": 360, "frame": 12, "fps": 30, "duration": 90, "props": {"a": 1} }
            ]
        }));
        assert_eq!(n.mask.as_ref().unwrap().mode, MaskMode::InvertedAlpha);
        let c = n.children();
        assert_eq!(c.len(), 4);
        let Content::Video(v) = &c[1].content else {
            unreachable!()
        };
        assert_eq!((v.time, v.volume, v.playback_rate), (1.5, 0.25, 2.0));
        let Content::Html(h) = &c[3].content else {
            unreachable!()
        };
        assert_eq!((h.width, h.height, h.frame), (640.0, 360.0, 12.0));
        assert_eq!(h.props.as_deref(), Some(r#"{"a":1}"#));
        let mut audio = Vec::new();
        crate::collect_audio(&n, &mut audio);
        assert_eq!(audio.len(), 2);
    }

    #[test]
    fn errors_are_descriptive() {
        let err = |v| from_value(v).unwrap_err().to_string();
        assert!(err(json!({"type": "wobble"})).contains("unknown node type"));
        assert!(err(json!({"type": "rect", "width": 1})).contains("height"));
        assert!(err(json!({"type": "path", "d": "M 0 0 L"})).contains("path"));
        assert!(err(json!({"type": "html", "html": "x"})).contains("width"));
    }

    #[test]
    fn stars_and_polygons_share_points() {
        let n = node(json!({"type": "star", "points": 6, "outerRadius": 40}));
        let Content::Shape(s) = &n.content else {
            unreachable!()
        };
        assert_eq!(
            s.geometry,
            Geometry::Star {
                points: 6,
                inner: 20.0,
                outer: 40.0
            }
        );
        let n = node(json!({"type": "polygon", "points": [[0, 0], [10, 0], [5, 8]]}));
        let Content::Shape(s) = &n.content else {
            unreachable!()
        };
        assert!(
            matches!(&s.geometry, Geometry::Polygon { points, closed: true } if points.len() == 3)
        );
    }
}
