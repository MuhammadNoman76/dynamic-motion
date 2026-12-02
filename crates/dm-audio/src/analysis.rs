//! Waveform and spectrum data for audio-reactive visuals.

use crate::SAMPLE_RATE;
use crate::decode::decode;
use anyhow::Result;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// A decoded sound (mono, 48 kHz) to drive visuals from.
///
/// ```no_run
/// use dm_audio::AudioData;
/// let music = AudioData::open("music.mp3").unwrap();
/// let time = 12.5;
/// let bars = music.spectrum(time, 32); // 32 values in 0..=1, bass first
/// let level = music.amplitude(time, 0.05);
/// let wave = music.waveform(time, 0.1, 200);
/// ```
#[derive(Debug)]
pub struct AudioData {
    pub sample_rate: u32,
    samples: Vec<f32>,
}

impl AudioData {
    /// Decode a file. Results are cached per path, so calling this from a scene function
    /// every frame is cheap.
    pub fn open(path: impl AsRef<Path>) -> Result<Arc<AudioData>> {
        static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<AudioData>>>> = OnceLock::new();
        let cache = CACHE.get_or_init(Default::default);
        let key = path.as_ref().to_path_buf();
        if let Some(d) = cache.lock().get(&key) {
            return Ok(d.clone());
        }
        let local = dm_assets::locate(&key, None)?;
        let mut samples = Vec::new();
        decode(&local, 0.0, None, 1.0, 1, |chunk| {
            samples.extend_from_slice(chunk);
            true
        })?;
        let data = Arc::new(AudioData {
            sample_rate: SAMPLE_RATE,
            samples,
        });
        cache.lock().insert(key, data.clone());
        Ok(data)
    }

    /// Wrap samples that are already in memory.
    pub fn from_samples(sample_rate: u32, samples: Vec<f32>) -> Self {
        AudioData {
            sample_rate: sample_rate.max(1),
            samples,
        }
    }

    /// Length in seconds.
    pub fn duration(&self) -> f64 {
        self.samples.len() as f64 / self.sample_rate as f64
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// The samples of the window `[time - window / 2, time + window / 2]`, clipped to the
    /// sound.
    fn window(&self, time: f64, window: f64) -> &[f32] {
        let sr = self.sample_rate as f64;
        let a = ((time - window / 2.0) * sr).round().max(0.0) as usize;
        let b = ((time + window / 2.0) * sr).round().max(0.0) as usize;
        let n = self.samples.len();
        &self.samples[a.min(n)..b.min(n)]
    }

    /// Loudness (RMS, `0..=1`) of the `window` seconds around `time`.
    pub fn amplitude(&self, time: f64, window: f64) -> f64 {
        let w = self.window(time, window.max(1.0 / self.sample_rate as f64));
        if w.is_empty() {
            return 0.0;
        }
        let sum: f64 = w.iter().map(|s| (*s as f64) * (*s as f64)).sum();
        (sum / w.len() as f64).sqrt()
    }

    /// `points` signed peak values (`-1..=1`) across the `window` seconds around `time`,
    /// ready to be drawn as an oscilloscope line.
    pub fn waveform(&self, time: f64, window: f64, points: usize) -> Vec<f32> {
        let w = self.window(time, window);
        let points = points.max(1);
        if w.is_empty() {
            return vec![0.0; points];
        }
        (0..points)
            .map(|i| {
                let a = i * w.len() / points;
                let b = ((i + 1) * w.len() / points).max(a + 1).min(w.len());
                w[a.min(w.len() - 1)..b]
                    .iter()
                    .fold(0.0f32, |m, s| if s.abs() > m.abs() { *s } else { m })
            })
            .collect()
    }

    /// `bins` frequency magnitudes (`0..=1`) at `time`, lowest frequency first. Bands are
    /// spaced logarithmically, like an equaliser display, covering 40 Hz to 16 kHz.
    pub fn spectrum(&self, time: f64, bins: usize) -> Vec<f32> {
        let bins = bins.clamp(1, 1024);
        const N: usize = 4096;
        let sr = self.sample_rate as f64;
        let centre = (time * sr).round() as i64;
        let mut re = vec![0f32; N];
        let mut im = vec![0f32; N];
        for (i, r) in re.iter_mut().enumerate() {
            let idx = centre - (N / 2) as i64 + i as i64;
            if idx >= 0 && (idx as usize) < self.samples.len() {
                let hann = 0.5 - 0.5 * (2.0 * PI * i as f32 / (N - 1) as f32).cos();
                *r = self.samples[idx as usize] * hann;
            }
        }
        fft(&mut re, &mut im);
        // A full-scale sine has magnitude N / 4 under a Hann window.
        let norm = 4.0 / N as f32;
        let mags: Vec<f32> = re[..N / 2]
            .iter()
            .zip(&im[..N / 2])
            .map(|(r, i)| (r * r + i * i).sqrt() * norm)
            .collect();
        let hz_per_bin = sr / N as f64;
        let (lo, hi) = (40.0f64, 16_000.0f64.min(sr / 2.0));
        let edge = |k: usize| lo * (hi / lo).powf(k as f64 / bins as f64);
        (0..bins)
            .map(|b| {
                let a = (edge(b) / hz_per_bin).floor() as usize;
                let z = ((edge(b + 1) / hz_per_bin).ceil() as usize).max(a + 1);
                let band = &mags[a.min(N / 2 - 1)..z.min(N / 2)];
                band.iter().fold(0.0f32, |m, v| m.max(*v)).min(1.0)
            })
            .collect()
    }
}

/// In-place radix-2 FFT. `re.len()` must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    // Bit reversal.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, amp: f32, secs: f32) -> AudioData {
        let n = (SAMPLE_RATE as f32 * secs) as usize;
        AudioData::from_samples(
            SAMPLE_RATE,
            (0..n)
                .map(|i| (2.0 * PI * freq * i as f32 / SAMPLE_RATE as f32).sin() * amp)
                .collect(),
        )
    }

    #[test]
    fn fft_finds_a_pure_tone() {
        let n = 1024;
        let mut re: Vec<f32> = (0..n)
            .map(|i| (2.0 * PI * 64.0 * i as f32 / n as f32).cos())
            .collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
        assert!((mag(64) - n as f32 / 2.0).abs() < 0.5);
        assert!(mag(63) < 0.5 && mag(65) < 0.5 && mag(10) < 0.5);
    }

    #[test]
    fn amplitude_is_rms() {
        let a = sine(440.0, 0.8, 1.0);
        assert!((a.duration() - 1.0).abs() < 1e-6);
        assert!((a.amplitude(0.5, 0.1) - 0.8 / 2f64.sqrt()).abs() < 0.01);
        assert_eq!(a.amplitude(5.0, 0.1), 0.0);
    }

    #[test]
    fn spectrum_peaks_in_the_right_band() {
        let a = sine(1000.0, 0.9, 1.0);
        let bins = a.spectrum(0.5, 32);
        assert_eq!(bins.len(), 32);
        let peak = bins
            .iter()
            .enumerate()
            .max_by(|x, y| x.1.total_cmp(y.1))
            .map(|(i, _)| i)
            .unwrap();
        // 1 kHz on a 40 Hz to 16 kHz log scale with 32 bands lands in band 17.
        assert_eq!(peak, 17);
        assert!(bins[peak] > 0.8 && bins[peak] <= 1.0);
        assert!(bins[2] < 0.01 && bins[30] < 0.01);
    }

    #[test]
    fn waveform_has_requested_points_and_range() {
        let a = sine(100.0, 0.5, 1.0);
        let w = a.waveform(0.5, 0.1, 64);
        assert_eq!(w.len(), 64);
        let peak = w.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.45 && peak <= 0.5 + 1e-6);
        assert_eq!(a.waveform(9.0, 0.1, 8), vec![0.0; 8]);
    }
}
