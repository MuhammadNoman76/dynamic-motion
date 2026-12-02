//! # dm-export
//!
//! Turns compositions into files: multi-threaded frame rendering streamed in order into
//! FFmpeg (H.264, H.265, VP9, AV1, ProRes, ProRes 4444, GIF), or written as PNG
//! sequences / stills. The soundtrack is mixed natively from the composition's audio
//! tracks and from every sound and video clip in the scene, with per-frame volume.

pub mod codec;
mod ffmpeg;
mod pipeline;

pub use codec::Codec;
pub use ffmpeg::{ffmpeg_available, fps_arg};
pub use pipeline::{ExportOptions, ExportStats, Progress, export, render_still};
