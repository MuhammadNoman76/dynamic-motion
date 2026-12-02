//! Keyframe tracks for any [`Lerp`] value.

use crate::easing::Easing;
use crate::math::Lerp;
use serde::{Deserialize, Serialize};

/// A value at a point in time. `easing` controls how the animation *arrives* at this keyframe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyframe<T> {
    /// Frame number.
    #[serde(alias = "t", alias = "frame")]
    pub at: f64,
    #[serde(alias = "v")]
    pub value: T,
    #[serde(default, alias = "ease")]
    pub easing: Easing,
}

/// A keyframed animation track.
///
/// ```
/// use dm_core::{Track, Easing};
/// let x = Track::new(0.0)
///     .key(30.0, 100.0).ease(Easing::OutCubic)
///     .hold(20.0)
///     .key(80.0, 0.0);
/// assert_eq!(x.at(0.0), 0.0);
/// assert_eq!(x.at(40.0), 100.0);
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Track<T> {
    keys: Vec<Keyframe<T>>,
}

impl<T: Lerp> Track<T> {
    /// A track starting at frame 0 with `initial`.
    pub fn new(initial: T) -> Self {
        Track {
            keys: vec![Keyframe {
                at: 0.0,
                value: initial,
                easing: Easing::Linear,
            }],
        }
    }

    /// Build from explicit keyframes (sorted by time automatically).
    pub fn from_keys(mut keys: Vec<Keyframe<T>>) -> Self {
        keys.sort_by(|a, b| a.at.total_cmp(&b.at));
        Track { keys }
    }

    /// Add a keyframe at absolute `frame` (linear arrival; chain [`Track::ease`] to change).
    pub fn key(mut self, frame: f64, value: T) -> Self {
        self.insert(Keyframe {
            at: frame,
            value,
            easing: Easing::Linear,
        });
        self
    }

    /// Add a keyframe `frames` after the last one.
    pub fn then(self, frames: f64, value: T) -> Self {
        let at = self.last_time() + frames;
        self.key(at, value)
    }

    /// Hold the current value for `frames`.
    pub fn hold(self, frames: f64) -> Self {
        let v = self.keys.last().map(|k| k.value.clone());
        match v {
            Some(v) => {
                let at = self.last_time() + frames;
                self.key(at, v).ease(Easing::Hold)
            }
            None => self,
        }
    }

    /// Set the easing used to arrive at the most recently added keyframe.
    pub fn ease(mut self, easing: Easing) -> Self {
        if let Some(k) = self.keys.last_mut() {
            k.easing = easing;
        }
        self
    }

    fn insert(&mut self, k: Keyframe<T>) {
        let idx = self.keys.partition_point(|e| e.at <= k.at);
        self.keys.insert(idx, k);
    }

    fn last_time(&self) -> f64 {
        self.keys.last().map(|k| k.at).unwrap_or(0.0)
    }

    pub fn keys(&self) -> &[Keyframe<T>] {
        &self.keys
    }

    /// Frame of the last keyframe.
    pub fn end(&self) -> f64 {
        self.last_time()
    }

    /// Evaluate at `frame`. Values hold before the first and after the last keyframe.
    ///
    /// # Panics
    /// Panics if the track has no keyframes.
    pub fn at(&self, frame: f64) -> T {
        let keys = &self.keys;
        assert!(!keys.is_empty(), "Track has no keyframes");
        if frame <= keys[0].at {
            return keys[0].value.clone();
        }
        let last = keys.len() - 1;
        if frame >= keys[last].at {
            return keys[last].value.clone();
        }
        let i = keys.partition_point(|k| k.at <= frame) - 1;
        let (a, b) = (&keys[i], &keys[i + 1]);
        let span = b.at - a.at;
        if span <= 0.0 {
            return b.value.clone();
        }
        let t = b.easing.apply((frame - a.at) / span);
        a.value.lerp(&b.value, t)
    }
}

/// A property that is either constant or keyframed. Deserializes from a plain value
/// or from an array of keyframes `[{ "t": 0, "v": 0 }, { "t": 30, "v": 1, "ease": "easeOutCubic" }]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Animated<T> {
    Static(T),
    Keyframes(Track<T>),
}

impl<T: Default> Default for Animated<T> {
    fn default() -> Self {
        Animated::Static(T::default())
    }
}

impl<T: Lerp> Animated<T> {
    pub fn at(&self, frame: f64) -> T {
        match self {
            Animated::Static(v) => v.clone(),
            Animated::Keyframes(t) => t.at(frame),
        }
    }

    pub fn is_animated(&self) -> bool {
        matches!(self, Animated::Keyframes(_))
    }
}

impl<T> From<T> for Animated<T> {
    fn from(v: T) -> Self {
        Animated::Static(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vec2;

    #[test]
    fn track_basics() {
        let t = Track::new(0.0).key(10.0, 10.0).key(20.0, 0.0);
        assert_eq!(t.at(-5.0), 0.0);
        assert_eq!(t.at(5.0), 5.0);
        assert_eq!(t.at(10.0), 10.0);
        assert_eq!(t.at(15.0), 5.0);
        assert_eq!(t.at(99.0), 0.0);
    }

    #[test]
    fn hold_and_then() {
        let t = Track::new(1.0).hold(10.0).then(10.0, 3.0);
        assert_eq!(t.at(5.0), 1.0);
        assert_eq!(t.at(15.0), 2.0);
        assert_eq!(t.end(), 20.0);
    }

    #[test]
    fn easing_applies_on_arrival() {
        let t = Track::new(0.0_f64).key(10.0, 1.0).ease(Easing::InQuad);
        assert!((t.at(5.0) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn animated_serde() {
        let a: Animated<f64> = serde_json::from_str("5").unwrap();
        assert_eq!(a.at(100.0), 5.0);
        let b: Animated<f64> =
            serde_json::from_str(r#"[{"t":0,"v":0},{"t":10,"v":100,"ease":"easeInQuad"}]"#)
                .unwrap();
        assert!((b.at(5.0) - 25.0).abs() < 1e-9);
        let c: Animated<Vec2> =
            serde_json::from_str(r#"[{"t":0,"v":[0,0]},{"t":10,"v":[10,20]}]"#).unwrap();
        assert_eq!(c.at(5.0), Vec2::new(5.0, 10.0));
        let d: Animated<Vec2> = serde_json::from_str("[3, 4]").unwrap();
        assert_eq!(d.at(0.0), Vec2::new(3.0, 4.0));
    }
}
