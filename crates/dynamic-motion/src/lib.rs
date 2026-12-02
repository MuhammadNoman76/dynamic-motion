//! # Dynamic Motion
//!
//! Create professional motion graphics and videos with code - natively in Rust.
//!
//! A video is a [`Composition`](scene::Composition): a pure function from a frame to a scene
//! description. Dynamic Motion renders those scenes with a native multi-threaded rasterizer
//! and streams them into FFmpeg. A browser is only involved for the layers you ask it
//! for ([`FrameCtx::html`](scene::FrameCtx::html)); everything else stays native.
//!
//! ```no_run
//! use dynamic_motion::prelude::*;
//!
//! fn main() {
//!     App::new()
//!         .composition(Composition::new("Hello", 1920, 1080, 30.0, 120, |ctx| {
//!             let s = ctx.spring(Spring::new().config(SpringConfig::wobbly()));
//!             group([
//!                 ctx.background(Paint::linear(135.0, [Color::hex("#0f172a"), Color::hex("#312e81")])),
//!                 text("Hello, Dynamic Motion")
//!                     .font_size(110.0)
//!                     .bold()
//!                     .pos(ctx.center())
//!                     .scale(s),
//!             ])
//!         }))
//!         .run();
//! }
//! ```
//!
//! Then: `cargo run --release -- render Hello -o out/hello.mp4`, or just `cargo run` to
//! open the live preview.

pub mod app;
pub mod project;
pub mod templates;

pub use app::App;
pub use dm_assets as assets;
pub use dm_audio as audio;
pub use dm_core as core;
pub use dm_export as export;
#[cfg(feature = "preview")]
pub use dm_preview as preview;
pub use dm_render as render;
pub use dm_scene as scene;

/// Everything needed to author videos.
pub mod prelude {
    pub use crate::App;
    pub use dm_audio::AudioData;
    pub use dm_export::Codec;
    pub use dm_render::MotionBlur;
    pub use dm_scene::prelude::*;
    pub use dm_scene::{Pixels, Resolved, Series, TransitionSeries};
}
