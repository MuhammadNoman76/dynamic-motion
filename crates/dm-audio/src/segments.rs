//! Turning tracks and scene sounds into mixer segments.

use crate::decode::probe;
use crate::mixer::{Gain, Segment};
use dm_scene::{AudioEmitter, AudioTrack};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Resolves sources to local files and remembers which ones have no usable audio, so a
/// missing file or a silent video clip is reported once instead of once per frame.
#[derive(Default)]
struct Sources {
    known: HashMap<PathBuf, Option<(PathBuf, f64)>>,
}

impl Sources {
    /// Local path and duration in seconds, or `None` when there is nothing to play.
    /// `explicit` sources (audio tracks and audio nodes) warn when they have no audio;
    /// video clips without a soundtrack are simply silent.
    fn get(&mut self, src: &Path, root: Option<&Path>, explicit: bool) -> Option<(PathBuf, f64)> {
        if let Some(k) = self.known.get(src) {
            return k.clone();
        }
        let found = match dm_assets::locate(src, root) {
            Err(e) => {
                eprintln!("warning: audio source {}: {e:#}", src.display());
                None
            }
            Ok(path) if !path.exists() => {
                eprintln!("warning: audio file not found: {}", path.display());
                None
            }
            Ok(path) => match probe(&path) {
                Ok(Some(info)) => Some((path, info.duration)),
                Ok(None) => {
                    if explicit {
                        eprintln!("warning: {} has no audio stream", path.display());
                    }
                    None
                }
                Err(e) => {
                    eprintln!("warning: {e:#}");
                    None
                }
            },
        };
        self.known.insert(src.to_path_buf(), found.clone());
        found
    }
}

/// Segments for composition-level tracks. `range_start` is the first exported frame; the
/// output timeline starts there.
pub fn track_segments(
    tracks: &[AudioTrack],
    fps: f64,
    comp_duration: u32,
    range_start: u32,
    asset_root: Option<&Path>,
) -> Vec<Segment> {
    let mut sources = Sources::default();
    let mut out = Vec::new();
    for t in tracks {
        let Some((path, src_duration)) = sources.get(&t.src, asset_root, true) else {
            continue;
        };
        let rate = if t.playback_rate > 0.0 {
            t.playback_rate
        } else {
            1.0
        };
        let end = t
            .duration
            .map(|d| t.start + d)
            .unwrap_or(comp_duration as f64)
            .min(comp_duration as f64);
        let length = end - t.start;
        if length <= 0.0 {
            continue;
        }
        let gain_values = |from: f64, frames: f64| -> Vec<f32> {
            (0..=frames.ceil() as usize)
                .map(|i| t.gain_at(from + i as f64, length) as f32)
                .collect()
        };
        let offset = (t.start - range_start as f64) / fps;
        // One pass through the source covers this many timeline frames.
        let pass = (src_duration - t.trim_start).max(0.0) / rate * fps;
        if t.looped && pass >= 1.0 {
            let mut at = 0.0;
            while at < length {
                let len = pass.min(length - at);
                out.push(Segment {
                    src: path.clone(),
                    start: offset + at / fps,
                    media_start: t.trim_start,
                    length: len / fps,
                    rate,
                    gain: Gain {
                        fps,
                        values: gain_values(at, len),
                    },
                });
                at += pass;
            }
        } else {
            out.push(Segment {
                src: path,
                start: offset,
                media_start: t.trim_start,
                length: length / fps,
                rate,
                gain: Gain {
                    fps,
                    values: gain_values(0.0, length),
                },
            });
        }
    }
    out
}

struct Open {
    src: PathBuf,
    path: PathBuf,
    first_frame: usize,
    media_start: f64,
    last_time: f64,
    /// Declared speed, used until two frames reveal the real one.
    rate: f64,
    measured: bool,
    volumes: Vec<f32>,
    touched: bool,
}

impl Open {
    fn close(self, fps: f64) -> Segment {
        let frames = self.volumes.len();
        // Hold the last gain to the end of the last frame.
        let mut values = self.volumes;
        if let Some(&last) = values.last() {
            values.push(last);
        }
        Segment {
            src: self.path,
            start: self.first_frame as f64 / fps,
            media_start: self.media_start.max(0.0),
            length: frames as f64 / fps,
            rate: self.rate,
            gain: Gain { fps, values },
        }
    }
}

/// Segments for the sounds found in a scene. `frames[i]` holds the emitters of the `i`-th
/// exported frame (see [`dm_scene::collect_audio`]).
///
/// A sound that keeps playing from one frame to the next becomes one continuous segment,
/// with the per-frame volumes as its gain envelope. Sequences, loops, freezes and speed
/// changes show up as jumps in source time and simply start new segments.
pub fn scene_segments(
    frames: &[Vec<AudioEmitter>],
    fps: f64,
    asset_root: Option<&Path>,
) -> Vec<Segment> {
    let mut sources = Sources::default();
    let mut open: Vec<Open> = Vec::new();
    let mut out = Vec::new();
    for (f, emitters) in frames.iter().enumerate() {
        for o in &mut open {
            o.touched = false;
        }
        for e in emitters {
            if e.playback_rate <= 0.01 {
                continue;
            }
            // Continue the open segment this emitter extends, if any.
            let cont = open.iter_mut().find(|o| {
                if o.touched || o.src != e.src {
                    return false;
                }
                let step = (e.time - o.last_time) * fps;
                if o.measured {
                    (step - o.rate).abs() <= 0.002 * o.rate.max(1.0)
                } else {
                    (0.05..=16.0).contains(&step)
                }
            });
            match cont {
                Some(o) => {
                    if !o.measured {
                        o.rate = (e.time - o.last_time) * fps;
                        o.measured = true;
                    }
                    o.last_time = e.time;
                    o.volumes.push(e.volume as f32);
                    o.touched = true;
                }
                None => {
                    let Some((path, _)) = sources.get(&e.src, asset_root, false) else {
                        continue;
                    };
                    open.push(Open {
                        src: e.src.clone(),
                        path,
                        first_frame: f,
                        media_start: e.time,
                        last_time: e.time,
                        rate: e.playback_rate,
                        measured: false,
                        volumes: vec![e.volume as f32],
                        touched: true,
                    });
                }
            }
        }
        let (keep, done): (Vec<Open>, Vec<Open>) = open.into_iter().partition(|o| o.touched);
        open = keep;
        out.extend(done.into_iter().map(|o| o.close(fps)));
    }
    out.extend(open.into_iter().map(|o| o.close(fps)));
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real (tiny) media file so probing works. `None` when FFmpeg is not installed.
    fn tone() -> Option<PathBuf> {
        static TONE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
        TONE.get_or_init(|| {
            let path =
                std::env::temp_dir().join(format!("dm-audio-tone-{}.wav", std::process::id()));
            let samples: Vec<f32> = (0..crate::SAMPLE_RATE * 2)
                .flat_map(|i| {
                    let s = (i as f32 * 440.0 * std::f32::consts::TAU / crate::SAMPLE_RATE as f32)
                        .sin()
                        * 0.5;
                    [s, s]
                })
                .collect();
            crate::write_wav(&path, &samples).ok()?;
            probe(&path).ok().flatten().map(|_| path)
        })
        .clone()
    }

    fn emit(src: &Path, time: f64, volume: f64) -> AudioEmitter {
        AudioEmitter {
            src: src.to_path_buf(),
            time,
            volume,
            playback_rate: 1.0,
        }
    }

    #[test]
    fn continuous_playback_is_one_segment() {
        let Some(src) = tone() else { return };
        let fps = 30.0;
        let frames: Vec<Vec<AudioEmitter>> = (0..30)
            .map(|f| vec![emit(&src, 0.5 + f as f64 / fps, f as f64 / 30.0)])
            .collect();
        let segs = scene_segments(&frames, fps, None);
        assert_eq!(segs.len(), 1);
        let s = &segs[0];
        assert_eq!((s.start, s.media_start), (0.0, 0.5));
        assert!((s.length - 1.0).abs() < 1e-9);
        assert!((s.rate - 1.0).abs() < 1e-9);
        assert_eq!(s.gain.values.len(), 31);
        assert!((s.gain.at(0.5) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn loops_gaps_and_speed_split_segments() {
        let Some(src) = tone() else { return };
        let fps = 30.0;
        let mut frames: Vec<Vec<AudioEmitter>> = Vec::new();
        // 10 frames, a jump back to the start (a loop), 10 frames at double speed,
        // 5 silent frames, then 5 more frames.
        for f in 0..10 {
            frames.push(vec![emit(&src, f as f64 / fps, 1.0)]);
        }
        for f in 0..10 {
            frames.push(vec![emit(&src, f as f64 * 2.0 / fps, 1.0)]);
        }
        frames.extend((0..5).map(|_| Vec::new()));
        for f in 0..5 {
            frames.push(vec![emit(&src, 1.0 + f as f64 / fps, 1.0)]);
        }
        let segs = scene_segments(&frames, fps, None);
        assert_eq!(segs.len(), 3);
        assert!((segs[0].length - 10.0 / fps).abs() < 1e-9);
        assert!((segs[1].rate - 2.0).abs() < 1e-9);
        assert!((segs[1].start - 10.0 / fps).abs() < 1e-9);
        assert!((segs[2].start - 25.0 / fps).abs() < 1e-9);
        assert_eq!(segs[2].media_start, 1.0);
    }

    #[test]
    fn two_copies_of_one_source_stay_apart() {
        let Some(src) = tone() else { return };
        let fps = 30.0;
        let frames: Vec<Vec<AudioEmitter>> = (0..6)
            .map(|f| {
                vec![
                    emit(&src, f as f64 / fps, 1.0),
                    emit(&src, 1.0 + f as f64 / fps, 0.5),
                ]
            })
            .collect();
        let segs = scene_segments(&frames, fps, None);
        assert_eq!(segs.len(), 2);
        assert!(segs.iter().all(|s| (s.length - 0.2).abs() < 1e-9));
    }

    #[test]
    fn tracks_loop_and_respect_the_export_range() {
        let Some(src) = tone() else { return };
        // A 2 s source looped over 150 frames at 30 fps, exported from frame 30.
        let track = AudioTrack::new(&src).looped().fade_in(15.0);
        let segs = track_segments(&[track], 30.0, 150, 30, None);
        assert_eq!(segs.len(), 3);
        assert!((segs[0].start + 1.0).abs() < 1e-9);
        assert!((segs[1].start - 1.0).abs() < 1e-9);
        assert!((segs[2].length - 1.0).abs() < 1e-9);
        assert_eq!(segs[0].gain.values[0], 0.0);
        assert_eq!(segs[0].gain.values[15], 1.0);

        let missing = AudioTrack::new("definitely-not-here.mp3");
        assert!(track_segments(&[missing], 30.0, 150, 0, None).is_empty());
    }

    #[test]
    fn mixing_applies_gain_and_position() {
        let Some(src) = tone() else { return };
        let seg = Segment {
            src,
            start: 0.5,
            media_start: 0.0,
            length: 0.5,
            rate: 1.0,
            gain: Gain {
                fps: 2.0,
                values: vec![1.0, 0.0],
            },
        };
        let out = crate::mix(&[seg], 1.5);
        let peak = |from: f64, to: f64| -> f32 {
            let a = (from * crate::SAMPLE_RATE as f64) as usize * 2;
            let b = (to * crate::SAMPLE_RATE as f64) as usize * 2;
            out[a..b].iter().fold(0.0f32, |m, s| m.max(s.abs()))
        };
        assert_eq!(peak(0.0, 0.49), 0.0, "nothing before the segment starts");
        assert!(peak(0.5, 0.6) > 0.35, "full volume at the start");
        assert!(peak(0.9, 0.99) < 0.12, "faded out towards the end");
        assert_eq!(peak(1.05, 1.5), 0.0, "nothing after it ends");
    }
}
