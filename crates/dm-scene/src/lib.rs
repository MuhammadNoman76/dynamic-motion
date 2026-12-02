//! # dm-scene
//!
//! The declarative scene description of Dynamic Motion. A composition is a pure function
//! `FrameCtx -> Node`: given a (possibly fractional) frame, describe what is on screen.
//! The renderer turns that description into pixels.
//!
//! ```
//! use dm_scene::prelude::*;
//!
//! let comp = Composition::new("Hello", 1280, 720, 30.0, 90, |ctx| {
//!     let pop = ctx.spring(Spring::new().config(SpringConfig::wobbly()));
//!     group([
//!         ctx.background(Color::hex("#0f172a")),
//!         text("Hello").font_size(120.0).bold().at(ctx.width / 2.0, ctx.height / 2.0).scale(pop),
//!     ])
//! });
//! let node = comp.resolve(None).unwrap().node_at(15.0);
//! assert!(!node.is_empty());
//! ```

pub mod audio;
pub mod composition;
pub mod ctx;
pub mod effects;
pub mod fonts;
pub mod media;
pub mod node;
pub mod paint;
pub mod shape;
pub mod text;
pub mod transitions;
pub mod wire;

pub use audio::AudioTrack;
pub use composition::{Composition, Meta, Resolved, SceneFn};
pub use ctx::{FrameCtx, Series};
pub use effects::{ColorAdjust, Effect, Mask, MaskMode};
pub use fonts::GoogleFont;
pub use media::{
    AudioEmitter, AudioNode, Fit, HtmlNode, HtmlSource, ImageNode, ImageSource, MediaSize, Pixels,
    VideoNode, collect_audio, collect_sound_layers,
};
pub use node::{Anchor, BlendMode, Content, Node, Transform};
pub use paint::{LineCap, LineJoin, Paint, Stop, Stroke};
pub use shape::{Geometry, ShapeNode, Trim};
pub use text::{GlyphFn, GlyphInfo, GlyphStyle, TextAlign, TextNode, TextStyle};
pub use transitions::{Direction, Transition, TransitionKind, TransitionSeries};

/// Builder functions to create nodes.
pub mod build {
    pub use crate::media::{audio, html, html_url, image, image_pixels, video};
    pub use crate::node::{empty, group};
    pub use crate::shape::{
        arc, circle, ellipse, line, path, polygon, polyline, rect, regular_polygon, rounded_rect,
        star, try_path,
    };
    pub use crate::text::text;
}

/// Everything needed to author compositions.
pub mod prelude {
    pub use crate::build::*;
    pub use crate::{
        Anchor, AudioTrack, BlendMode, ColorAdjust, Composition, Direction, Effect, Fit, FrameCtx,
        GlyphInfo, GlyphStyle, GoogleFont, LineCap, LineJoin, Mask, MaskMode, Meta, Node, Paint,
        Stop, Stroke, TextAlign, Transition, TransitionKind,
    };
    pub use dm_core::{
        Animated, Color, Easing, Extrapolate, InterpolateOptions, Keyframe, Lerp, Spring,
        SpringConfig, Track, Vec2, clamp01, fbm2d, interpolate, interpolate_eased,
        interpolate_opts, interpolate_value, lerp, noise2d, noise3d, random, random_range, remap,
        spring, vec2,
    };
}
