//! # dm-audio
//!
//! Sound for Dynamic Motion.
//!
//! * [`mix`] renders a soundtrack natively: every source is decoded by FFmpeg, shaped by a
//!   gain envelope with one value per video frame, and summed. That is what makes
//!   per-frame volume (fades, ducking, swells driven by any function of the frame) and the
//!   soundtrack of video clips work.
//! * [`scene_segments`] turns the sounds found in a scene, frame by frame, into pieces of
//!   audio to mix; [`track_segments`] does the same for composition-level
//!   [`AudioTrack`](dm_scene::AudioTrack)s.
//! * [`AudioData`] gives scenes the waveform and spectrum of a sound for audio-reactive
//!   visuals.

mod analysis;
mod decode;
mod mixer;
mod segments;

pub use analysis::AudioData;
pub use decode::{SourceInfo, decode, probe};
pub use mixer::{Gain, Segment, mix, write_wav};
pub use segments::{scene_segments, track_segments};

/// Sample rate of everything this crate produces.
pub const SAMPLE_RATE: u32 = 48_000;
/// Mixes are interleaved stereo.
pub const CHANNELS: usize = 2;
