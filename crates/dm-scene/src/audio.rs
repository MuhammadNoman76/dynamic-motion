//! Soundtracks mixed into the exported video.

use dm_core::Animated;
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
    /// Linear gain, `1.0` = unchanged. Either a number or keyframes whose times are
    /// frames since the track started: `[{ "t": 0, "v": 1 }, { "t": 60, "v": 0.2 }]`.
    #[serde(default = "unity")]
    pub volume: Animated<f64>,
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

fn unity() -> Animated<f64> {
    Animated::Static(1.0)
}

impl AudioTrack {
    pub fn new(src: impl Into<PathBuf>) -> Self {
        AudioTrack {
            src: src.into(),
            start: 0.0,
            trim_start: 0.0,
            duration: None,
            volume: Animated::Static(1.0),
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

    /// Constant gain, or a keyframe track for automation (times are frames since the
    /// track started):
    ///
    /// ```
    /// use dm_scene::prelude::*;
    /// let duck = Track::new(1.0).key(60.0, 1.0).key(75.0, 0.25).key(200.0, 0.25).key(215.0, 1.0);
    /// let music = AudioTrack::new("music.mp3").volume(Animated::Keyframes(duck));
    /// ```
    pub fn volume(mut self, v: impl Into<Animated<f64>>) -> Self {
        self.volume = v.into();
        self
    }

    /// Gain at `frame` frames after the track started, including the fades. `length` is
    /// how long the track plays, in frames.
    pub fn gain_at(&self, frame: f64, length: f64) -> f64 {
        let mut g = self.volume.at(frame).max(0.0);
        if self.fade_in > 0.0 {
            g *= (frame / self.fade_in).clamp(0.0, 1.0);
        }
        if self.fade_out > 0.0 {
            g *= ((length - frame) / self.fade_out).clamp(0.0, 1.0);
        }
        g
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

#[cfg(test)]
mod tests {
    use super::*;
    use dm_core::Track;

    #[test]
    fn volume_accepts_numbers_and_keyframes() {
        let t: AudioTrack = serde_json::from_str(r#"{"src": "a.mp3", "volume": 0.5}"#).unwrap();
        assert_eq!(t.volume.at(10.0), 0.5);
        let t: AudioTrack = serde_json::from_str(
            r#"{"src": "a.mp3", "volume": [{"t": 0, "v": 0}, {"t": 10, "v": 1}]}"#,
        )
        .unwrap();
        assert!((t.volume.at(5.0) - 0.5).abs() < 1e-9);
        let t: AudioTrack = serde_json::from_str(r#"{"src": "a.mp3"}"#).unwrap();
        assert_eq!(t.volume.at(0.0), 1.0);
    }

    #[test]
    fn gain_combines_automation_and_fades() {
        let t = AudioTrack::new("a.mp3")
            .volume(Animated::Keyframes(Track::new(1.0).key(100.0, 0.5)))
            .fade_in(10.0)
            .fade_out(20.0);
        assert_eq!(t.gain_at(0.0, 100.0), 0.0);
        assert!((t.gain_at(5.0, 100.0) - 0.5 * 0.975).abs() < 1e-9);
        assert!((t.gain_at(50.0, 100.0) - 0.75).abs() < 1e-9);
        assert!((t.gain_at(90.0, 100.0) - 0.55 * 0.5).abs() < 1e-9);
    }
}
