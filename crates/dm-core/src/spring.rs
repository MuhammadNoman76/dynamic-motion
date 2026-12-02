//! Physically based springs, solved in closed form (no stepping, no drift, any frame order).

use serde::{Deserialize, Serialize};

/// Spring physics parameters. Defaults match the classic `mass 1 / stiffness 100 / damping 10`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpringConfig {
    pub mass: f64,
    pub stiffness: f64,
    pub damping: f64,
    /// Never go past the target value.
    pub overshoot_clamping: bool,
}

impl Default for SpringConfig {
    fn default() -> Self {
        SpringConfig {
            mass: 1.0,
            stiffness: 100.0,
            damping: 10.0,
            overshoot_clamping: false,
        }
    }
}

impl SpringConfig {
    pub const fn new(mass: f64, stiffness: f64, damping: f64) -> Self {
        SpringConfig {
            mass,
            stiffness,
            damping,
            overshoot_clamping: false,
        }
    }

    /// Soft and calm, slight overshoot.
    pub const fn gentle() -> Self {
        SpringConfig::new(1.0, 120.0, 14.0)
    }
    /// Playful with visible bounce.
    pub const fn wobbly() -> Self {
        SpringConfig::new(1.0, 180.0, 12.0)
    }
    /// Very bouncy.
    pub const fn bouncy() -> Self {
        SpringConfig::new(1.0, 200.0, 8.0)
    }
    /// Quick and firm.
    pub const fn stiff() -> Self {
        SpringConfig::new(1.0, 210.0, 20.0)
    }
    /// Slow and smooth.
    pub const fn slow() -> Self {
        SpringConfig::new(1.0, 280.0, 60.0)
    }
    /// Heavy, viscous.
    pub const fn molasses() -> Self {
        SpringConfig::new(1.0, 280.0, 120.0)
    }
    /// Fast with no overshoot at all (slightly over-critically damped, settles in ~0.6s) -
    /// the go-to for clean, premium UI motion.
    pub const fn snappy() -> Self {
        SpringConfig::new(1.0, 200.0, 30.0)
    }

    /// No bounce, long smooth tail (`damping: 200`), like the classic "smooth spring" recipe.
    pub const fn smooth() -> Self {
        SpringConfig::new(1.0, 100.0, 200.0)
    }

    pub fn overshoot_clamping(mut self, v: bool) -> Self {
        self.overshoot_clamping = v;
        self
    }

    /// Normalised progress (0 → 1) after `t` seconds, with initial velocity `v0` (units/s).
    pub fn progress(&self, t: f64, v0: f64) -> f64 {
        if t <= 0.0 {
            return 0.0;
        }
        let x = displacement(self, t, -1.0, v0);
        let p = 1.0 + x;
        if self.overshoot_clamping && p > 1.0 {
            1.0
        } else {
            p
        }
    }
}

/// Closed form displacement from target of a damped harmonic oscillator.
fn displacement(c: &SpringConfig, t: f64, x0: f64, v0: f64) -> f64 {
    let m = c.mass.max(1e-6);
    let k = c.stiffness.max(1e-6);
    let d = c.damping.max(0.0);
    let w0 = (k / m).sqrt();
    let zeta = d / (2.0 * (k * m).sqrt());
    if zeta < 1.0 {
        let wd = w0 * (1.0 - zeta * zeta).sqrt();
        let env = (-zeta * w0 * t).exp();
        env * (x0 * (wd * t).cos() + ((v0 + zeta * w0 * x0) / wd) * (wd * t).sin())
    } else if (zeta - 1.0).abs() < 1e-9 {
        let env = (-w0 * t).exp();
        env * (x0 + (v0 + w0 * x0) * t)
    } else {
        // Overdamped: sum of two decaying exponentials (numerically stable form).
        let s = (zeta * zeta - 1.0).sqrt();
        let r1 = -w0 * (zeta - s);
        let r2 = -w0 * (zeta + s);
        let c2 = (v0 - r1 * x0) / (r2 - r1);
        let c1 = x0 - c2;
        c1 * (r1 * t).exp() + c2 * (r2 * t).exp()
    }
}

/// How many frames until the spring settles within `threshold` of its target.
pub fn measure_spring(config: SpringConfig, fps: f64, threshold: f64) -> f64 {
    let fps = fps.max(1.0);
    let max_frames = (fps * 120.0) as usize;
    let mut last_outside = 0usize;
    let m = config.mass.max(1e-6);
    let k = config.stiffness.max(1e-6);
    let w0 = (k / m).sqrt();
    let zeta = config.damping.max(0.0) / (2.0 * (k * m).sqrt());
    for f in 0..=max_frames {
        let t = f as f64 / fps;
        let x = displacement(&config, t, -1.0, 0.0).abs();
        if x > threshold {
            last_outside = f;
        }
        if zeta < 1.0 {
            // Upper bound of the oscillation envelope.
            let wd = w0 * (1.0 - zeta * zeta).sqrt();
            let amp = (1.0 + (zeta * w0 / wd).powi(2)).sqrt();
            if amp * (-zeta * w0 * t).exp() < threshold {
                break;
            }
        } else if x < threshold {
            break;
        }
    }
    (last_outside + 1) as f64
}

/// A configured spring animation.
///
/// ```
/// use dm_core::{Spring, SpringConfig};
/// let s = Spring::new().config(SpringConfig::wobbly()).delay(10.0).to(200.0);
/// let v = s.at(30.0, 30.0); // value at frame 30 @ 30fps
/// assert!(v > 0.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Spring {
    pub config: SpringConfig,
    pub from: f64,
    pub to: f64,
    /// Frames to wait before starting.
    pub delay: f64,
    /// Stretch/compress the spring so that it settles in exactly this many frames.
    pub duration: Option<f64>,
    /// Initial velocity in normalised units per second.
    pub velocity: f64,
    /// Play the spring backwards (from `to` to `from`).
    pub reverse: bool,
}

impl Default for Spring {
    fn default() -> Self {
        Spring {
            config: SpringConfig::default(),
            from: 0.0,
            to: 1.0,
            delay: 0.0,
            duration: None,
            velocity: 0.0,
            reverse: false,
        }
    }
}

impl Spring {
    pub fn new() -> Self {
        Spring::default()
    }

    pub fn config(mut self, c: SpringConfig) -> Self {
        self.config = c;
        self
    }
    pub fn from(mut self, v: f64) -> Self {
        self.from = v;
        self
    }
    pub fn to(mut self, v: f64) -> Self {
        self.to = v;
        self
    }
    pub fn delay(mut self, frames: f64) -> Self {
        self.delay = frames;
        self
    }
    pub fn duration(mut self, frames: f64) -> Self {
        self.duration = Some(frames);
        self
    }
    pub fn velocity(mut self, v: f64) -> Self {
        self.velocity = v;
        self
    }
    pub fn reverse(mut self, r: bool) -> Self {
        self.reverse = r;
        self
    }
    pub fn mass(mut self, v: f64) -> Self {
        self.config.mass = v;
        self
    }
    pub fn stiffness(mut self, v: f64) -> Self {
        self.config.stiffness = v;
        self
    }
    pub fn damping(mut self, v: f64) -> Self {
        self.config.damping = v;
        self
    }
    pub fn clamp(mut self) -> Self {
        self.config.overshoot_clamping = true;
        self
    }

    /// Normalised progress (`0 → 1`, may overshoot) at `frame`.
    pub fn progress(&self, frame: f64, fps: f64) -> f64 {
        let fps = fps.max(1.0);
        let mut f = frame - self.delay;
        if let Some(d) = self.duration {
            if self.reverse {
                f = d - f;
            }
            let natural = measure_spring(self.config, fps, 0.005);
            if d > 0.0 {
                f *= natural / d;
            }
        } else if self.reverse {
            let natural = measure_spring(self.config, fps, 0.005);
            f = natural - f;
        }
        if f <= 0.0 {
            return 0.0;
        }
        self.config.progress(f / fps, self.velocity)
    }

    /// Animated value at `frame` (from `from` towards `to`).
    pub fn at(&self, frame: f64, fps: f64) -> f64 {
        let p = self.progress(frame, fps);
        self.from + (self.to - self.from) * p
    }
}

/// Default spring from 0 to 1 starting at frame 0.
pub fn spring(frame: f64, fps: f64) -> f64 {
    Spring::default().at(frame, fps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_and_settles() {
        assert_eq!(spring(0.0, 30.0), 0.0);
        let end = spring(300.0, 30.0);
        assert!((end - 1.0).abs() < 1e-3, "{end}");
    }

    #[test]
    fn overshoots_when_underdamped() {
        let max = (0..120)
            .map(|f| spring(f as f64, 30.0))
            .fold(f64::MIN, f64::max);
        assert!(max > 1.05, "default spring should overshoot, max {max}");
    }

    #[test]
    fn clamped_never_overshoots() {
        let s = Spring::new().clamp();
        for f in 0..200 {
            assert!(s.at(f as f64, 30.0) <= 1.0 + 1e-9);
        }
    }

    #[test]
    fn snappy_is_monotonic() {
        let s = Spring::new().config(SpringConfig::snappy());
        let mut prev = 0.0;
        for f in 0..300 {
            let v = s.at(f as f64, 60.0);
            assert!(v + 1e-12 >= prev, "frame {f}: {v} < {prev}");
            assert!(v <= 1.0 + 1e-9);
            prev = v;
        }
    }

    #[test]
    fn duration_stretches() {
        let s = Spring::new().duration(60.0);
        let v = s.at(60.0, 30.0);
        assert!((v - 1.0).abs() < 0.01, "{v}");
        let half = s.at(10.0, 30.0);
        assert!(half < 0.95);
    }

    #[test]
    fn delay() {
        let s = Spring::new().delay(10.0);
        assert_eq!(s.at(5.0, 30.0), 0.0);
        assert!(s.at(15.0, 30.0) > 0.0);
    }

    #[test]
    fn measure_is_reasonable() {
        let n = measure_spring(SpringConfig::default(), 30.0, 0.005);
        assert!(n > 10.0 && n < 120.0, "{n}");
    }
}
