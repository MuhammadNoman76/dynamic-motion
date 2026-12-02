//! # dm-export
//!
//! Turns compositions into files: multi-threaded frame rendering streamed in order into
//! FFmpeg (H.264, H.265, VP9, AV1, ProRes, ProRes 4444, GIF) with audio mixing, or
//! written as PNG sequences / stills.

mod audio;
pub mod codec;
mod ffmpeg;
mod pipeline;

pub use codec::Codec;
pub use ffmpeg::{ffmpeg_available, fps_arg};
pub use pipeline::{ExportOptions, ExportStats, Progress, export, render_still};
