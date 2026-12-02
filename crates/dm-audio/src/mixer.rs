//! The mixer: decode, shape with a per-frame gain envelope, sum.

use crate::decode::decode;
use crate::{CHANNELS, SAMPLE_RATE};
use anyhow::{Context, Result};
use std::io::Write;
use std::path::{Path, PathBuf};

/// A gain envelope with one value per video frame, linearly interpolated in between so
/// volume changes are free of zipper noise.
#[derive(Clone, Debug, PartialEq)]
pub struct Gain {
    pub fps: f64,
    /// `values[i]` is the gain `i` frames after the segment started. The last value holds.
    pub values: Vec<f32>,
}

impl Gain {
    pub fn constant(v: f32) -> Self {
        Gain {
            fps: 30.0,
            values: vec![v],
        }
    }

    /// Gain `t` seconds after the segment started.
    pub fn at(&self, t: f64) -> f32 {
        let Some(&last) = self.values.last() else {
            return 1.0;
        };
        let pos = (t * self.fps).max(0.0);
        let i = pos.floor() as usize;
        if i + 1 >= self.values.len() {
            return last;
        }
        let f = (pos - i as f64) as f32;
        self.values[i] + (self.values[i + 1] - self.values[i]) * f
    }

    pub fn is_silent(&self) -> bool {
        self.values.iter().all(|v| *v <= 0.0)
    }
}

/// A stretch of one source placed on the output timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    /// Local media file.
    pub src: PathBuf,
    /// Where the segment starts in the output, in seconds (may be negative: it started
    /// before the exported range).
    pub start: f64,
    /// Position in the source at `start`, in seconds.
    pub media_start: f64,
    /// Length on the output timeline in seconds.
    pub length: f64,
    /// Playback speed (source seconds per output second).
    pub rate: f64,
    pub gain: Gain,
}

/// Samples over which segment edges are faded to avoid clicks (about 1.3 ms).
const EDGE: usize = 64;

/// Mix `segments` into `total` seconds of interleaved stereo at 48 kHz. Sources that
/// cannot be decoded are skipped with a warning.
pub fn mix(segments: &[Segment], total: f64) -> Vec<f32> {
    let frames = (total.max(0.0) * SAMPLE_RATE as f64).round() as usize;
    let mut out = vec![0f32; frames * CHANNELS];
    let sr = SAMPLE_RATE as f64;
    for seg in segments {
        if seg.gain.is_silent() || seg.length <= 0.0 || seg.rate <= 0.0 {
            continue;
        }
        // Clip the part that lies before the output starts.
        let skip = (-seg.start).max(0.0);
        let length = (seg.length - skip).min(total - seg.start.max(0.0));
        if length <= 0.0 {
            continue;
        }
        let first = (seg.start.max(0.0) * sr).round() as usize;
        let count = ((length * sr).round() as usize).min(frames.saturating_sub(first));
        if count == 0 {
            continue;
        }
        let mut done = 0usize;
        let result = decode(
            &seg.src,
            seg.media_start + skip * seg.rate,
            Some(length),
            seg.rate,
            CHANNELS,
            |chunk| {
                for s in chunk.chunks_exact(CHANNELS) {
                    if done >= count {
                        return false;
                    }
                    let t = skip + done as f64 / sr;
                    let mut g = seg.gain.at(t);
                    // Only fade edges the mixer created; a segment clipped by the start of
                    // the range continues seamlessly.
                    if skip == 0.0 && done < EDGE {
                        g *= done as f32 / EDGE as f32;
                    }
                    if count - done <= EDGE {
                        g *= (count - done) as f32 / EDGE as f32;
                    }
                    let o = (first + done) * CHANNELS;
                    out[o] += s[0] * g;
                    out[o + 1] += s[1] * g;
                    done += 1;
                }
                true
            },
        );
        if let Err(e) = result {
            eprintln!("warning: skipping audio from {}: {e:#}", seg.src.display());
        }
    }
    for s in &mut out {
        *s = s.clamp(-1.0, 1.0);
    }
    out
}

/// Write interleaved stereo samples as a 32-bit float WAV file.
pub fn write_wav(path: &Path, samples: &[f32]) -> Result<()> {
    let data_len = (samples.len() * 4) as u32;
    let block = (CHANNELS * 4) as u16;
    let mut head = Vec::with_capacity(44);
    head.extend_from_slice(b"RIFF");
    head.extend_from_slice(&(36 + data_len).to_le_bytes());
    head.extend_from_slice(b"WAVEfmt ");
    head.extend_from_slice(&16u32.to_le_bytes());
    head.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    head.extend_from_slice(&(CHANNELS as u16).to_le_bytes());
    head.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    head.extend_from_slice(&(SAMPLE_RATE * block as u32).to_le_bytes());
    head.extend_from_slice(&block.to_le_bytes());
    head.extend_from_slice(&32u16.to_le_bytes());
    head.extend_from_slice(b"data");
    head.extend_from_slice(&data_len.to_le_bytes());

    let file =
        std::fs::File::create(path).with_context(|| format!("cannot write {}", path.display()))?;
    let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
    w.write_all(&head)?;
    for s in samples {
        w.write_all(&s.to_le_bytes())?;
    }
    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_interpolates_and_holds() {
        let g = Gain {
            fps: 10.0,
            values: vec![0.0, 1.0, 0.5],
        };
        assert_eq!(g.at(0.0), 0.0);
        assert!((g.at(0.05) - 0.5).abs() < 1e-6);
        assert!((g.at(0.15) - 0.75).abs() < 1e-6);
        assert_eq!(g.at(0.2), 0.5);
        assert_eq!(g.at(9.0), 0.5);
        assert_eq!(g.at(-1.0), 0.0);
        assert!(!g.is_silent());
        assert!(Gain::constant(0.0).is_silent());
    }

    #[test]
    fn wav_header_is_well_formed() {
        let path = std::env::temp_dir().join(format!("dm-audio-test-{}.wav", std::process::id()));
        write_wav(&path, &[0.0, 0.5, -0.5, 1.0]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(bytes.len(), 44 + 16);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 3);
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 16);
        assert_eq!(f32::from_le_bytes(bytes[48..52].try_into().unwrap()), 0.5);
    }

    #[test]
    fn empty_mix_is_silence_of_the_right_length() {
        let out = mix(&[], 0.5);
        assert_eq!(out.len(), 24_000 * CHANNELS);
        assert!(out.iter().all(|s| *s == 0.0));
    }
}
