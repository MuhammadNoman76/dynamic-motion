//! JSON video projects: timeline editing without writing Rust.
//!
//! ```json
//! {
//!   "width": 1920, "height": 1080, "fps": 30, "duration": 150,
//!   "background": "#0b1020",
//!   "layers": [
//!     { "type": "rect", "width": 600, "height": 8, "radius": 4,
//!       "fill": { "linear": { "angle": 90, "colors": ["#22d3ee", "#a78bfa"] } },
//!       "position": [960, 620], "enter": { "type": "wipe", "duration": 20 } },
//!     { "type": "text", "text": "Hello", "size": 140, "weight": 800,
//!       "enter": { "type": "slideUp", "duration": 18 },
//!       "animate": { "type": "rise", "stagger": 2 } }
//!   ]
//! }
//! ```
//!
//! Times (`start`, `duration`, keyframe `t`, animation durations) are in frames, or in
//! seconds with `"timeUnit": "seconds"`. Keyframe times are relative to the layer start.

use anyhow::{Context, Result, bail};
use dm_core::{Animated, Color, Easing, Spring, SpringConfig, Vec2};
use dm_scene::build::*;
use dm_scene::{
    AudioTrack, BlendMode, ColorAdjust, Composition, Content, Fit, FrameCtx, GlyphStyle,
    GoogleFont, LineCap, LineJoin, Node, Paint, TextAlign,
};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Unit for all time values in a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TimeUnit {
    #[default]
    Frames,
    Seconds,
}

/// A JSON video project.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Project {
    #[serde(default = "default_id")]
    pub id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "d1920")]
    pub width: u32,
    #[serde(default = "d1080")]
    pub height: u32,
    #[serde(default = "d30")]
    pub fps: f64,
    pub duration: f64,
    #[serde(default)]
    pub time_unit: TimeUnit,
    #[serde(default)]
    pub background: Option<Color>,
    /// Font files, directories or URLs.
    #[serde(default)]
    pub fonts: Vec<PathBuf>,
    /// Google Fonts families: `"Inter:400,700"` or `{ "family": "Inter", "weights": [400, 700] }`.
    #[serde(default)]
    pub google_fonts: Vec<GoogleFont>,
    #[serde(default)]
    pub audio: Vec<AudioTrack>,
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// Optional JSON-schema pointer; ignored.
    #[serde(default, rename = "$schema")]
    pub schema: Option<String>,
}

fn default_id() -> String {
    "Project".into()
}
fn d1920() -> u32 {
    1920
}
fn d1080() -> u32 {
    1080
}
fn d30() -> f64 {
    30.0
}
fn one() -> f64 {
    1.0
}
fn one_anim() -> Animated<f64> {
    Animated::Static(1.0)
}
fn one_vec() -> Animated<Vec2> {
    Animated::Static(Vec2::ONE)
}
fn size64() -> Animated<f64> {
    Animated::Static(64.0)
}

/// A timeline layer.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    #[serde(flatten)]
    pub kind: LayerKind,
    #[serde(default)]
    pub name: Option<String>,
    /// When the layer appears.
    #[serde(default)]
    pub start: f64,
    /// How long it stays (default: until the end).
    #[serde(default)]
    pub duration: Option<f64>,
    /// Defaults to the canvas centre (the origin for groups).
    #[serde(default)]
    pub position: Option<Animated<Vec2>>,
    /// Relative anchor, `[0.5, 0.5]` = centre.
    #[serde(default)]
    pub anchor: Option<Vec2>,
    #[serde(default = "one_vec")]
    pub scale: Animated<Vec2>,
    #[serde(default)]
    pub rotation: Animated<f64>,
    #[serde(default = "one_anim")]
    pub opacity: Animated<f64>,
    #[serde(default)]
    pub blur: Option<Animated<f64>>,
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default)]
    pub shadow: Option<ShadowSpec>,
    #[serde(default)]
    pub glow: Option<GlowSpec>,
    #[serde(default)]
    pub adjust: Option<ColorAdjust>,
    #[serde(default)]
    pub enter: Option<Anim>,
    #[serde(default)]
    pub exit: Option<Anim>,
}

/// Layer content.
#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LayerKind {
    Rect {
        width: Animated<f64>,
        height: Animated<f64>,
        #[serde(default)]
        radius: Animated<f64>,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<StrokeSpec>,
        #[serde(default)]
        trim: Option<TrimSpec>,
    },
    Ellipse {
        width: Animated<f64>,
        height: Animated<f64>,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<StrokeSpec>,
        #[serde(default)]
        trim: Option<TrimSpec>,
    },
    Circle {
        radius: Animated<f64>,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<StrokeSpec>,
        #[serde(default)]
        trim: Option<TrimSpec>,
    },
    Polygon {
        sides: u32,
        radius: Animated<f64>,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<StrokeSpec>,
        #[serde(default)]
        trim: Option<TrimSpec>,
    },
    Star {
        points: u32,
        inner_radius: Animated<f64>,
        outer_radius: Animated<f64>,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<StrokeSpec>,
        #[serde(default)]
        trim: Option<TrimSpec>,
    },
    Path {
        d: String,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<StrokeSpec>,
        #[serde(default)]
        trim: Option<TrimSpec>,
    },
    Text {
        text: String,
        #[serde(default)]
        font: Option<String>,
        #[serde(default = "size64")]
        size: Animated<f64>,
        #[serde(default)]
        weight: Option<u16>,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<StrokeSpec>,
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        line_height: Option<f64>,
        #[serde(default)]
        letter_spacing: Animated<f64>,
        #[serde(default)]
        max_width: Option<f64>,
        /// Typewriter speed in characters per time unit.
        #[serde(default)]
        typewriter: Option<f64>,
        /// Per-glyph entrance animation.
        #[serde(default)]
        animate: Option<TextAnim>,
    },
    Image {
        src: PathBuf,
        #[serde(default)]
        width: Option<f64>,
        #[serde(default)]
        height: Option<f64>,
        #[serde(default)]
        fit: Fit,
        #[serde(default)]
        radius: f64,
    },
    Video {
        src: PathBuf,
        #[serde(default)]
        width: Option<f64>,
        #[serde(default)]
        height: Option<f64>,
        #[serde(default)]
        fit: Fit,
        #[serde(default)]
        radius: f64,
        /// Seconds to skip at the start of the source.
        #[serde(default)]
        trim_start: f64,
        #[serde(default = "one")]
        playback_rate: f64,
        /// Gain of the clip's own soundtrack; a number or keyframes.
        #[serde(default = "one_anim")]
        volume: Animated<f64>,
        #[serde(default)]
        muted: bool,
    },
    /// A sound. Draws nothing; `start` and `duration` place it on the timeline.
    Audio {
        src: PathBuf,
        /// Seconds to skip at the start of the source.
        #[serde(default)]
        trim_start: f64,
        #[serde(default = "one")]
        playback_rate: f64,
        /// A number or keyframes.
        #[serde(default = "one_anim")]
        volume: Animated<f64>,
    },
    /// A web page rendered by the installed browser: real CSS layout, web fonts, emoji.
    /// CSS animations follow the timeline.
    Html {
        /// Markup (a fragment or a whole document).
        #[serde(default)]
        html: Option<String>,
        /// A `.html` file or URL to load instead.
        #[serde(default)]
        src: Option<PathBuf>,
        #[serde(default)]
        css: Option<String>,
        /// Extra `<head>` markup: fonts, stylesheets, scripts.
        #[serde(default)]
        head: Option<String>,
        /// Viewport size in CSS pixels; defaults to the canvas.
        #[serde(default)]
        width: Option<f64>,
        #[serde(default)]
        height: Option<f64>,
        /// `false` captures once, `true` every frame; detected when omitted.
        #[serde(default)]
        animated: Option<bool>,
        #[serde(default)]
        radius: f64,
    },
    Group {
        #[serde(default)]
        layers: Vec<Layer>,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrokeSpec {
    pub color: Paint,
    #[serde(default = "one_anim")]
    pub width: Animated<f64>,
    #[serde(default)]
    pub cap: LineCap,
    #[serde(default)]
    pub join: LineJoin,
    #[serde(default)]
    pub dash: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrimSpec {
    #[serde(default)]
    pub start: Animated<f64>,
    #[serde(default = "one_anim")]
    pub end: Animated<f64>,
    #[serde(default)]
    pub offset: Animated<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadowSpec {
    #[serde(default = "shadow_color")]
    pub color: Color,
    #[serde(default)]
    pub x: f64,
    #[serde(default = "d12")]
    pub y: f64,
    #[serde(default = "d24")]
    pub blur: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlowSpec {
    pub color: Color,
    #[serde(default = "d24")]
    pub radius: f64,
    #[serde(default = "one")]
    pub strength: f64,
}

fn shadow_color() -> Color {
    Color::BLACK.with_alpha(0.45)
}
fn d12() -> f64 {
    12.0
}
fn d24() -> f64 {
    24.0
}

/// Entrance / exit animation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnimKind {
    Fade,
    SlideUp,
    SlideDown,
    SlideLeft,
    SlideRight,
    Scale,
    Pop,
    Blur,
    Rotate,
    Wipe,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Anim {
    #[serde(rename = "type")]
    pub kind: AnimKind,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub ease: Option<Easing>,
    /// Travel distance for slides, in pixels.
    #[serde(default)]
    pub distance: Option<f64>,
}

/// Per-glyph text animation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextAnimKind {
    Rise,
    Fade,
    Pop,
    Wave,
    Spin,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextAnim {
    #[serde(rename = "type")]
    pub kind: TextAnimKind,
    /// Delay between glyphs.
    #[serde(default)]
    pub stagger: Option<f64>,
    /// Duration of each glyph's animation.
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub ease: Option<Easing>,
}

impl Project {
    /// Parse a project from JSON text. Unknown layer keys produce warnings on stderr.
    pub fn from_json(text: &str) -> Result<Project> {
        let p: Project = serde_json::from_str(text).context("invalid project JSON")?;
        p.validate()?;
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
            for w in unknown_layer_keys(&v) {
                eprintln!("warning: {w}");
            }
        }
        Ok(p)
    }

    /// Load a project file.
    pub fn load(path: &Path) -> Result<Project> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        Project::from_json(&text).with_context(|| format!("in {}", path.display()))
    }

    fn validate(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            bail!("width and height must be positive");
        }
        if self.fps <= 0.0 {
            bail!("fps must be positive");
        }
        if self.duration <= 0.0 {
            bail!("duration must be positive");
        }
        fn check(layers: &[Layer]) -> Result<()> {
            for l in layers {
                match &l.kind {
                    LayerKind::Path { d, .. } => {
                        try_path(d).map_err(|e| anyhow::anyhow!("invalid path data {d:?}: {e}"))?;
                    }
                    LayerKind::Group { layers } => check(layers)?,
                    _ => {}
                }
            }
            Ok(())
        }
        check(&self.layers)
    }

    /// Frames per time unit.
    fn unit(&self) -> f64 {
        match self.time_unit {
            TimeUnit::Frames => 1.0,
            TimeUnit::Seconds => self.fps,
        }
    }

    /// Duration in frames.
    pub fn duration_frames(&self) -> u32 {
        (self.duration * self.unit()).round().max(1.0) as u32
    }

    /// Turn the project into a renderable composition.
    pub fn into_composition(self) -> Composition {
        let unit = self.unit();
        let mut comp_audio = self.audio.clone();
        for a in &mut comp_audio {
            a.start *= unit;
            a.duration = a.duration.map(|d| d * unit);
            a.fade_in *= unit;
            a.fade_out *= unit;
        }
        let frames = self.duration_frames();
        let project = Arc::new(self);
        let p = project.clone();
        let mut comp = Composition::new(
            project.id.clone(),
            project.width,
            project.height,
            project.fps,
            frames,
            move |ctx| {
                let t = ctx.frame / unit;
                let total = p.duration;
                group(p.layers.iter().map(|l| eval_layer(l, t, total, ctx, unit)))
            },
        )
        .describe(project.description.clone())
        .background(project.background.unwrap_or(Color::BLACK));
        for a in comp_audio {
            comp = comp.audio(a);
        }
        for f in &project.fonts {
            comp = comp.font(f.clone());
        }
        comp.google_fonts = project.google_fonts.clone();
        comp
    }
}

const COMMON_KEYS: &[&str] = &[
    "type", "name", "start", "duration", "position", "anchor", "scale", "rotation", "opacity",
    "blur", "blend", "shadow", "glow", "adjust", "enter", "exit",
];

fn kind_keys(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "rect" => &["width", "height", "radius", "fill", "stroke", "trim"],
        "ellipse" => &["width", "height", "fill", "stroke", "trim"],
        "circle" => &["radius", "fill", "stroke", "trim"],
        "polygon" => &["sides", "radius", "fill", "stroke", "trim"],
        "star" => &[
            "points",
            "innerRadius",
            "outerRadius",
            "fill",
            "stroke",
            "trim",
        ],
        "path" => &["d", "fill", "stroke", "trim"],
        "text" => &[
            "text",
            "font",
            "size",
            "weight",
            "italic",
            "fill",
            "stroke",
            "align",
            "lineHeight",
            "letterSpacing",
            "maxWidth",
            "typewriter",
            "animate",
        ],
        "image" => &["src", "width", "height", "fit", "radius"],
        "video" => &[
            "src",
            "width",
            "height",
            "fit",
            "radius",
            "trimStart",
            "playbackRate",
            "volume",
            "muted",
        ],
        "audio" => &["src", "trimStart", "playbackRate", "volume"],
        "html" => &[
            "html", "src", "css", "head", "width", "height", "animated", "radius",
        ],
        "group" => &["layers"],
        _ => return None,
    })
}

/// Keys in layer objects that the format does not know (likely typos).
fn unknown_layer_keys(project: &serde_json::Value) -> Vec<String> {
    fn walk(layers: &serde_json::Value, path: &str, out: &mut Vec<String>) {
        let Some(arr) = layers.as_array() else { return };
        for (i, l) in arr.iter().enumerate() {
            let Some(obj) = l.as_object() else { continue };
            let kind = obj.get("type").and_then(|t| t.as_str()).unwrap_or("");
            let here = format!("{path}[{i}]");
            let Some(allowed) = kind_keys(kind) else {
                continue;
            };
            for k in obj.keys() {
                if !COMMON_KEYS.contains(&k.as_str()) && !allowed.contains(&k.as_str()) {
                    out.push(format!("{here} ({kind}): unknown key {k:?} is ignored"));
                }
            }
            if let Some(children) = obj.get("layers") {
                walk(children, &format!("{here}.layers"), out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(layers) = project.get("layers") {
        walk(layers, "layers", &mut out);
    }
    out
}

fn shape_style(
    mut n: Node,
    fill: &Option<Paint>,
    stroke: &Option<StrokeSpec>,
    trim: &Option<TrimSpec>,
    t: f64,
) -> Node {
    match fill {
        Some(f) => n = n.fill(f.clone()),
        None if stroke.is_some() => n = n.no_fill(),
        None => {}
    }
    if let Some(s) = stroke {
        n = n
            .stroke(s.color.clone(), s.width.at(t))
            .line_cap(s.cap)
            .line_join(s.join);
        if let Some(d) = &s.dash {
            n = n.dash(d, 0.0);
        }
    }
    if let Some(tr) = trim {
        n = n
            .trim(tr.start.at(t), tr.end.at(t))
            .trim_offset(tr.offset.at(t));
    }
    n
}

fn eval_layer(l: &Layer, t: f64, parent_len: f64, ctx: &FrameCtx, unit: f64) -> Node {
    let local = t - l.start;
    let len = l.duration.unwrap_or(parent_len - l.start);
    if local < 0.0 || local >= len {
        return Node::empty();
    }
    let lt = local; // keyframe time
    let mut n = match &l.kind {
        LayerKind::Rect {
            width,
            height,
            radius,
            fill,
            stroke,
            trim,
        } => shape_style(
            rect(width.at(lt), height.at(lt)).radius(radius.at(lt)),
            fill,
            stroke,
            trim,
            lt,
        ),
        LayerKind::Ellipse {
            width,
            height,
            fill,
            stroke,
            trim,
        } => shape_style(ellipse(width.at(lt), height.at(lt)), fill, stroke, trim, lt),
        LayerKind::Circle {
            radius,
            fill,
            stroke,
            trim,
        } => shape_style(circle(radius.at(lt)), fill, stroke, trim, lt),
        LayerKind::Polygon {
            sides,
            radius,
            fill,
            stroke,
            trim,
        } => shape_style(
            regular_polygon(*sides, radius.at(lt)),
            fill,
            stroke,
            trim,
            lt,
        ),
        LayerKind::Star {
            points,
            inner_radius,
            outer_radius,
            fill,
            stroke,
            trim,
        } => shape_style(
            star(*points, inner_radius.at(lt), outer_radius.at(lt)),
            fill,
            stroke,
            trim,
            lt,
        ),
        LayerKind::Path {
            d,
            fill,
            stroke,
            trim,
        } => match try_path(d) {
            Ok(p) => shape_style(p, fill, stroke, trim, lt),
            Err(_) => Node::empty(),
        },
        LayerKind::Text {
            text: s,
            font,
            size,
            weight,
            italic,
            fill,
            stroke,
            align,
            line_height,
            letter_spacing,
            max_width,
            typewriter,
            animate,
        } => {
            let px = size.at(lt);
            let mut n = text(s.clone())
                .font_size(px)
                .align(*align)
                .letter_spacing(letter_spacing.at(lt));
            if let Some(f) = font {
                n = n.font(f);
            }
            if let Some(w) = weight {
                n = n.weight(*w);
            }
            if *italic {
                n = n.italic();
            }
            if let Some(f) = fill {
                n = n.fill(f.clone());
            }
            if let Some(s) = stroke {
                n = n.stroke(s.color.clone(), s.width.at(lt));
            }
            if let Some(h) = line_height {
                n = n.line_height(*h);
            }
            if let Some(w) = max_width {
                n = n.max_width(*w);
            }
            if let Some(speed) = typewriter {
                n = n.reveal(lt * speed);
            }
            if let Some(a) = animate {
                n = apply_text_anim(n, a, lt, unit, ctx.fps, px);
            }
            n
        }
        LayerKind::Image {
            src,
            width,
            height,
            fit,
            radius,
        } => media_size(image(src.clone()), *width, *height)
            .fit(*fit)
            .radius(*radius),
        LayerKind::Video {
            src,
            width,
            height,
            fit,
            radius,
            trim_start,
            playback_rate,
            volume,
            muted,
        } => {
            let secs = lt * unit / ctx.fps;
            let mut n = media_size(
                video(src.clone(), trim_start + secs * playback_rate),
                *width,
                *height,
            )
            .fit(*fit)
            .radius(*radius)
            .volume(if *muted { 0.0 } else { volume.at(lt) });
            if let Content::Video(v) = &mut n.content {
                v.playback_rate = *playback_rate;
            }
            n
        }
        LayerKind::Audio {
            src,
            trim_start,
            playback_rate,
            volume,
        } => {
            let secs = lt * unit / ctx.fps;
            let mut n = audio(src.clone(), trim_start + secs * playback_rate).volume(volume.at(lt));
            if let Content::Audio(a) = &mut n.content {
                a.playback_rate = *playback_rate;
            }
            n
        }
        LayerKind::Html {
            html: markup,
            src,
            css,
            head,
            width,
            height,
            animated,
            radius,
        } => {
            let (w, h) = (width.unwrap_or(ctx.width), height.unwrap_or(ctx.height));
            let mut n = match (markup, src) {
                (Some(m), _) => html(m, w, h),
                (None, Some(s)) => html_url(s.clone(), w, h),
                (None, None) => return Node::empty(),
            };
            if let Content::Html(page) = &mut n.content {
                page.css = css.as_deref().map(Into::into);
                page.head = head.as_deref().map(Into::into);
                page.frame = local * unit;
                page.fps = ctx.fps;
                page.duration = len * unit;
                page.animated = *animated;
                page.radius = *radius;
            }
            n
        }
        LayerKind::Group { layers } => {
            group(layers.iter().map(|c| eval_layer(c, local, len, ctx, unit)))
        }
    };

    let is_group = matches!(l.kind, LayerKind::Group { .. });
    let pos = match &l.position {
        Some(p) => p.at(lt),
        None if is_group => Vec2::ZERO,
        None => ctx.center(),
    };
    n = n.pos(pos);
    if let Some(a) = l.anchor {
        n = n.anchor(a.x, a.y);
    }
    let s = l.scale.at(lt);
    n = n
        .scale_xy(s.x, s.y)
        .rotate(l.rotation.at(lt))
        .opacity(l.opacity.at(lt).clamp(0.0, 1.0))
        .blend(l.blend);
    if let Some(b) = &l.blur {
        n = n.blur(b.at(lt));
    }
    if let Some(a) = &l.adjust {
        n = n.adjust(*a);
    }
    if let Some(g) = &l.glow {
        n = n.glow(g.color, g.radius, g.strength);
    }
    if let Some(s) = &l.shadow {
        n = n.shadow(s.color, s.x, s.y, s.blur);
    }

    let default_dur = 15.0 / unit;
    if let Some(e) = &l.enter {
        let d = e.duration.unwrap_or(default_dur).max(1e-6);
        if local < d {
            let p = e.ease.unwrap_or(Easing::OutCubic).apply(local / d);
            n = apply_anim(n, e, p, true, local * unit, ctx, d * unit);
        }
    }
    if let Some(x) = &l.exit {
        let d = x.duration.unwrap_or(default_dur).max(1e-6);
        let into = local - (len - d);
        if into > 0.0 {
            let q = x.ease.unwrap_or(Easing::InCubic).apply(into / d);
            n = apply_anim(n, x, 1.0 - q, false, (d - into) * unit, ctx, d * unit);
        }
    }
    n
}

fn media_size(n: Node, w: Option<f64>, h: Option<f64>) -> Node {
    match (w, h) {
        (Some(w), Some(h)) => n.size(w, h),
        (Some(w), None) => n.width(w),
        (None, Some(h)) => n.height(h),
        (None, None) => n,
    }
}

/// `p` is visibility progress: 0 = hidden, 1 = fully in.
fn apply_anim(
    n: Node,
    a: &Anim,
    p: f64,
    entering: bool,
    frames_in: f64,
    ctx: &FrameCtx,
    frames_total: f64,
) -> Node {
    let dist = a.distance.unwrap_or(80.0);
    let pc = p.clamp(0.0, 1.0);
    match a.kind {
        AnimKind::Fade => n.opacity(pc),
        AnimKind::SlideUp => n
            .offset(0.0, dist * (1.0 - p) * if entering { 1.0 } else { -1.0 })
            .opacity(pc),
        AnimKind::SlideDown => n
            .offset(0.0, -dist * (1.0 - p) * if entering { 1.0 } else { -1.0 })
            .opacity(pc),
        AnimKind::SlideLeft => n
            .offset(dist * (1.0 - p) * if entering { 1.0 } else { -1.0 }, 0.0)
            .opacity(pc),
        AnimKind::SlideRight => n
            .offset(-dist * (1.0 - p) * if entering { 1.0 } else { -1.0 }, 0.0)
            .opacity(pc),
        AnimKind::Scale => n.scale(0.6 + 0.4 * p).opacity(pc),
        AnimKind::Pop => {
            let s = if entering {
                Spring::new()
                    .config(SpringConfig::wobbly())
                    .duration(frames_total * 1.6)
                    .at(frames_in, ctx.fps)
            } else {
                p
            };
            n.scale(s.max(0.0)).opacity(pc.min(1.0))
        }
        AnimKind::Blur => n.blur((1.0 - pc) * 24.0).opacity(pc),
        AnimKind::Rotate => n
            .rotate((1.0 - p) * if entering { -90.0 } else { 90.0 })
            .opacity(pc),
        AnimKind::Wipe => {
            // Reveal left to right through a mask covering the layer's growing extent.
            let w = ctx.width * 2.0;
            let m = rect(w * pc, ctx.height * 4.0)
                .anchor(0.0, 0.5)
                .at(-ctx.width * 0.5, ctx.height / 2.0);
            group([n]).mask(m)
        }
    }
}

fn apply_text_anim(n: Node, a: &TextAnim, t: f64, unit: f64, fps: f64, size: f64) -> Node {
    let stagger = a.stagger.unwrap_or(2.0 / unit);
    let dur = a.duration.unwrap_or(14.0 / unit).max(1e-6);
    let ease = a.ease.unwrap_or(Easing::SMOOTH);
    let kind = a.kind;
    n.per_glyph(move |g| {
        let local = t - g.index as f64 * stagger;
        let p = ease.apply((local / dur).clamp(0.0, 1.0));
        match kind {
            TextAnimKind::Rise => GlyphStyle::default()
                .offset(0.0, (1.0 - p) * size * 0.7)
                .opacity(p),
            TextAnimKind::Fade => GlyphStyle::default().opacity(p),
            TextAnimKind::Pop => {
                let s = Spring::new()
                    .config(SpringConfig::wobbly())
                    .at(local * unit, fps);
                GlyphStyle::default().scale(s.max(0.0)).opacity(p)
            }
            TextAnimKind::Wave => {
                let phase = t * unit / fps * 6.0 - g.index as f64 * 0.45;
                GlyphStyle::default()
                    .offset(0.0, phase.sin() * size * 0.12)
                    .opacity(p)
            }
            TextAnimKind::Spin => GlyphStyle::default()
                .rotate((1.0 - p) * -180.0)
                .scale(p.max(0.0))
                .opacity(p),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{
        "id": "Sample", "width": 640, "height": 360, "fps": 30, "duration": 60,
        "background": "#0b1020",
        "audio": [{ "src": "music.mp3", "volume": 0.5 }],
        "layers": [
          { "type": "rect", "width": 200, "height": 100, "radius": 12, "fill": "#6366f1",
            "position": [{ "t": 0, "v": [0, 180] }, { "t": 20, "v": [320, 180], "ease": "easeOutBack" }],
            "enter": { "type": "fade" }, "exit": { "type": "slideUp", "duration": 10 } },
          { "type": "text", "text": "Hi", "size": 48, "start": 10, "duration": 30,
            "animate": { "type": "rise" } },
          { "type": "group", "position": [10, 10], "layers": [
              { "type": "circle", "radius": 20, "stroke": { "color": "#fff", "width": 4 },
                "trim": { "end": [{ "t": 0, "v": 0 }, { "t": 30, "v": 1 }] } }
          ] },
          { "type": "path", "d": "M0 0 L100 0 L50 80 Z", "fill": { "linear": { "angle": 45, "colors": ["#f00", "#00f"] } } }
        ]
    }"##;

    #[test]
    fn parses_and_evaluates() {
        let p = Project::from_json(SAMPLE).unwrap();
        assert_eq!(p.layers.len(), 4);
        let comp = p.into_composition();
        let r = comp.resolve(None).unwrap();
        assert_eq!(r.meta.duration, 60);
        assert_eq!(r.audio.len(), 1);
        let n0 = r.node_at(0.0);
        // Text has not started yet at frame 0.
        assert_eq!(n0.children().len(), 3);
        let n15 = r.node_at(15.0);
        assert_eq!(n15.children().len(), 4);
    }

    #[test]
    fn seconds_unit() {
        let p = Project::from_json(
            r#"{ "duration": 2, "timeUnit": "seconds", "fps": 25, "layers": [
                { "type": "rect", "width": 10, "height": 10, "start": 1 } ] }"#,
        )
        .unwrap();
        assert_eq!(p.duration_frames(), 50);
        let r = p.into_composition().resolve(None).unwrap();
        assert!(r.node_at(10.0).is_empty());
        assert!(!r.node_at(30.0).is_empty());
    }

    #[test]
    fn camel_case_fields_and_unknown_keys() {
        let text = r#"{ "duration": 10, "layers": [
            { "type": "text", "text": "x", "letterSpacing": 4, "maxWidth": 300, "colour": "red" },
            { "type": "star", "points": 5, "innerRadius": 10, "outerRadius": 20 } ] }"#;
        let p = Project::from_json(text).unwrap();
        match &p.layers[0].kind {
            LayerKind::Text {
                max_width,
                letter_spacing,
                ..
            } => {
                assert_eq!(*max_width, Some(300.0));
                assert_eq!(letter_spacing.at(0.0), 4.0);
            }
            _ => panic!("expected text"),
        }
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        let w = unknown_layer_keys(&v);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("colour"));
    }

    #[test]
    fn rejects_bad_paths_and_unknown_fields() {
        assert!(
            Project::from_json(
                r#"{ "duration": 10, "layers": [{ "type": "path", "d": "nope" }] }"#
            )
            .is_err()
        );
        assert!(Project::from_json(r#"{ "duration": 10, "bogus": 1 }"#).is_err());
    }
}

#[cfg(test)]
mod example_projects {
    use super::*;

    #[test]
    fn bundled_examples_parse_and_evaluate() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/projects");
        let mut n = 0;
        for entry in std::fs::read_dir(&dir).expect("examples/projects exists") {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let p = Project::load(&path).unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
            let r = p.into_composition().resolve(None).unwrap();
            for f in [0, r.meta.duration / 2, r.meta.duration - 1] {
                let _ = r.node_at(f as f64);
            }
            n += 1;
        }
        assert!(n >= 3, "expected bundled example projects, found {n}");
    }
}
