//! Range mapping - the workhorse of every animation.

use crate::easing::Easing;
use crate::math::Lerp;

/// What happens when the input is outside of the input range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Extrapolate {
    /// Hold the edge value (default - what you want 95% of the time in motion design).
    #[default]
    Clamp,
    /// Keep going linearly along the edge segment.
    Extend,
    /// Return the input unchanged.
    Identity,
}

/// Options for [`interpolate_opts`].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct InterpolateOptions {
    pub easing: Easing,
    pub left: Extrapolate,
    pub right: Extrapolate,
}

impl InterpolateOptions {
    pub fn eased(easing: Easing) -> Self {
        InterpolateOptions {
            easing,
            ..Default::default()
        }
    }

    pub fn ease(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    /// Extend linearly on both sides.
    pub fn extend(mut self) -> Self {
        self.left = Extrapolate::Extend;
        self.right = Extrapolate::Extend;
        self
    }

    pub fn left(mut self, e: Extrapolate) -> Self {
        self.left = e;
        self
    }

    pub fn right(mut self, e: Extrapolate) -> Self {
        self.right = e;
        self
    }
}

/// Map `x` from `input` to `output`, clamped at both ends.
///
/// ```
/// use dm_core::interpolate;
/// // Fade in over the first 30 frames.
/// assert_eq!(interpolate(15.0, &[0.0, 30.0], &[0.0, 1.0]), 0.5);
/// // Multi-segment: in, hold, out.
/// let o = interpolate(100.0, &[0.0, 20.0, 80.0, 100.0], &[0.0, 1.0, 1.0, 0.0]);
/// assert_eq!(o, 0.0);
/// ```
///
/// # Panics
/// Panics when the ranges have different lengths, fewer than two entries, or when
/// `input` is not strictly increasing.
pub fn interpolate(x: f64, input: &[f64], output: &[f64]) -> f64 {
    interpolate_opts(x, input, output, InterpolateOptions::default())
}

/// [`interpolate`] with an easing curve applied to every segment.
pub fn interpolate_eased(x: f64, input: &[f64], output: &[f64], easing: Easing) -> f64 {
    interpolate_opts(x, input, output, InterpolateOptions::eased(easing))
}

/// Fully configurable interpolation.
pub fn interpolate_opts(x: f64, input: &[f64], output: &[f64], opts: InterpolateOptions) -> f64 {
    validate(input, output.len());
    let (i, t) = match locate(x, input, opts) {
        Located::Segment(i, t) => (i, t),
        Located::Identity => return x,
    };
    output[i] + (output[i + 1] - output[i]) * t
}

/// Interpolate any [`Lerp`] value (colors, vectors, ...) across a range. Always clamps.
pub fn interpolate_value<T: Lerp>(x: f64, input: &[f64], output: &[T], easing: Easing) -> T {
    validate(input, output.len());
    let opts = InterpolateOptions::eased(easing);
    match locate(x, input, opts) {
        Located::Segment(i, t) => output[i].lerp(&output[i + 1], t),
        Located::Identity => output[0].clone(),
    }
}

enum Located {
    Segment(usize, f64),
    Identity,
}

fn validate(input: &[f64], out_len: usize) {
    assert!(
        input.len() >= 2,
        "interpolate: inputRange must have at least 2 entries"
    );
    assert_eq!(
        input.len(),
        out_len,
        "interpolate: inputRange ({}) and outputRange ({}) must have the same length",
        input.len(),
        out_len
    );
    for w in input.windows(2) {
        assert!(
            w[1] > w[0],
            "interpolate: inputRange must be strictly increasing, got {input:?}"
        );
    }
}

fn locate(x: f64, input: &[f64], opts: InterpolateOptions) -> Located {
    let n = input.len();
    let seg = if x <= input[0] {
        0
    } else if x >= input[n - 1] {
        n - 2
    } else {
        // Ranges are tiny in practice; a linear scan beats binary search here.
        let mut i = 0;
        while i < n - 2 && x > input[i + 1] {
            i += 1;
        }
        i
    };
    let (a, b) = (input[seg], input[seg + 1]);
    let mut t = (x - a) / (b - a);
    if t < 0.0 {
        match opts.left {
            Extrapolate::Clamp => t = 0.0,
            Extrapolate::Extend => {}
            Extrapolate::Identity => return Located::Identity,
        }
    } else if t > 1.0 {
        match opts.right {
            Extrapolate::Clamp => t = 1.0,
            Extrapolate::Extend => {}
            Extrapolate::Identity => return Located::Identity,
        }
    }
    let eased = if (0.0..=1.0).contains(&t) {
        opts.easing.apply(t)
    } else {
        t
    };
    Located::Segment(seg, eased)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    #[test]
    fn basic() {
        assert_eq!(interpolate(0.0, &[0.0, 10.0], &[0.0, 100.0]), 0.0);
        assert_eq!(interpolate(5.0, &[0.0, 10.0], &[0.0, 100.0]), 50.0);
        assert_eq!(interpolate(20.0, &[0.0, 10.0], &[0.0, 100.0]), 100.0);
        assert_eq!(interpolate(-5.0, &[0.0, 10.0], &[0.0, 100.0]), 0.0);
    }

    #[test]
    fn extend_and_identity() {
        let o = InterpolateOptions::default().extend();
        assert_eq!(
            interpolate_opts(20.0, &[0.0, 10.0], &[0.0, 100.0], o),
            200.0
        );
        let o = InterpolateOptions::default().right(Extrapolate::Identity);
        assert_eq!(interpolate_opts(20.0, &[0.0, 10.0], &[0.0, 100.0], o), 20.0);
    }

    #[test]
    fn multi_segment() {
        let i = [0.0, 10.0, 20.0, 30.0];
        let o = [0.0, 1.0, 1.0, 0.0];
        assert_eq!(interpolate(15.0, &i, &o), 1.0);
        assert_eq!(interpolate(25.0, &i, &o), 0.5);
    }

    #[test]
    fn reversed_output() {
        assert_eq!(interpolate(2.5, &[0.0, 10.0], &[1.0, 0.0]), 0.75);
    }

    #[test]
    fn values() {
        let c = interpolate_value(
            5.0,
            &[0.0, 10.0],
            &[Color::BLACK, Color::WHITE],
            Easing::Linear,
        );
        assert!(c.r > 0.3 && c.r < 0.7);
    }

    #[test]
    #[should_panic]
    fn non_monotonic_panics() {
        interpolate(1.0, &[0.0, 0.0], &[0.0, 1.0]);
    }
}
