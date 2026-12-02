//! Soundtracks mixed into the exported video.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// An audio file placed on the timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrack {
    pub src: PathBuf,
    /// Composition frame at which the track starts.
    #[serde(default)]
    pub start: f64,
    /// Seconds to skip at the beginning of the source.
    #[serde(default)]
    pub trim_start: f64,
    /// Length in frames (defaults to the rest of the composition).
    #[serde(default)]
    pub duration: Option<f64>,
    /// Linear gain, `1.0` = unchanged.
    #[serde(default = "one")]
    pub volume: f64,
    /// Fade-in length in frames.
    #[serde(default)]
    pub fade_in: f64,
    /// Fade-out length in frames.
    #[serde(default)]
    pub fade_out: f64,
    /// Loop the source to fill the duration.
    #[serde(default, rename = "loop")]
    pub looped: bool,
    /// Playback speed (0.5 - 2.0 keeps pitch-corrected quality).
    #[serde(default = "one")]
    pub playback_rate: f64,
}

fn one() -> f64 {
    1.0
}

impl AudioTrack {
    pub fn new(src: impl Into<PathBuf>) -> Self {
        AudioTrack {
            src: src.into(),
            start: 0.0,
            trim_start: 0.0,
            duration: None,
            volume: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            looped: false,
            playback_rate: 1.0,
        }
    }

    /// Start at composition frame `frame`.
    pub fn at(mut self, frame: f64) -> Self {
        self.start = frame;
        self
    }

    /// Skip the first `seconds` of the source.
    pub fn trim_start(mut self, seconds: f64) -> Self {
        self.trim_start = seconds;
        self
    }

    pub fn duration(mut self, frames: f64) -> Self {
        self.duration = Some(frames);
        self
    }

    pub fn volume(mut self, v: f64) -> Self {
        self.volume = v;
        self
    }

    pub fn fade_in(mut self, frames: f64) -> Self {
        self.fade_in = frames;
        self
    }

    pub fn fade_out(mut self, frames: f64) -> Self {
        self.fade_out = frames;
        self
    }

    pub fn looped(mut self) -> Self {
        self.looped = true;
        self
    }

    pub fn playback_rate(mut self, r: f64) -> Self {
        self.playback_rate = r;
        self
    }
}
