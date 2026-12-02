//! Easing curves: the complete Penner set, CSS cubic-bezier curves and steps.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::f64::consts::PI;
use std::fmt;
use std::str::FromStr;

/// An easing curve mapping linear progress `t ∈ [0, 1]` to eased progress.
///
/// Parse from strings like `"easeOutCubic"`, `"out-cubic"`, `"ease-in-out"` (CSS),
/// `"cubic-bezier(0.4, 0, 0.2, 1)"` or `"steps(4)"`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Easing {
    #[default]
    Linear,
    InQuad,
    OutQuad,
    InOutQuad,
    InCubic,
    OutCubic,
    InOutCubic,
    InQuart,
    OutQuart,
    InOutQuart,
    InQuint,
    OutQuint,
    InOutQuint,
    InSine,
    OutSine,
    InOutSine,
    InExpo,
    OutExpo,
    InOutExpo,
    InCirc,
    OutCirc,
    InOutCirc,
    InBack,
    OutBack,
    InOutBack,
    InElastic,
    OutElastic,
    InOutElastic,
    InBounce,
    OutBounce,
    InOutBounce,
    /// CSS-style `cubic-bezier(x1, y1, x2, y2)`.
    CubicBezier(f64, f64, f64, f64),
    /// Jump in `n` equal steps (CSS `steps(n, end)`).
    Steps(u32),
    /// Hold the start value until the very end.
    Hold,
}

const NAMED: &[(&str, Easing)] = &[
    ("linear", Easing::Linear),
    ("inquad", Easing::InQuad),
    ("outquad", Easing::OutQuad),
    ("inoutquad", Easing::InOutQuad),
    ("incubic", Easing::InCubic),
    ("outcubic", Easing::OutCubic),
    ("inoutcubic", Easing::InOutCubic),
    ("inquart", Easing::InQuart),
    ("outquart", Easing::OutQuart),
    ("inoutquart", Easing::InOutQuart),
    ("inquint", Easing::InQuint),
    ("outquint", Easing::OutQuint),
    ("inoutquint", Easing::InOutQuint),
    ("insine", Easing::InSine),
    ("outsine", Easing::OutSine),
    ("inoutsine", Easing::InOutSine),
    ("inexpo", Easing::InExpo),
    ("outexpo", Easing::OutExpo),
    ("inoutexpo", Easing::InOutExpo),
    ("incirc", Easing::InCirc),
    ("outcirc", Easing::OutCirc),
    ("inoutcirc", Easing::InOutCirc),
    ("inback", Easing::InBack),
    ("outback", Easing::OutBack),
    ("inoutback", Easing::InOutBack),
    ("inelastic", Easing::InElastic),
    ("outelastic", Easing::OutElastic),
    ("inoutelastic", Easing::InOutElastic),
    ("inbounce", Easing::InBounce),
    ("outbounce", Easing::OutBounce),
    ("inoutbounce", Easing::InOutBounce),
    ("hold", Easing::Hold),
];

impl Easing {
    /// CSS `ease`.
    pub const EASE: Easing = Easing::CubicBezier(0.25, 0.1, 0.25, 1.0);
    /// CSS `ease-in`.
    pub const EASE_IN: Easing = Easing::CubicBezier(0.42, 0.0, 1.0, 1.0);
    /// CSS `ease-out`.
    pub const EASE_OUT: Easing = Easing::CubicBezier(0.0, 0.0, 0.58, 1.0);
    /// CSS `ease-in-out`.
    pub const EASE_IN_OUT: Easing = Easing::CubicBezier(0.42, 0.0, 0.58, 1.0);
    /// Material Design "standard" curve - a great default for UI motion.
    pub const STANDARD: Easing = Easing::CubicBezier(0.4, 0.0, 0.2, 1.0);
    /// Material Design 3 "emphasized decelerate".
    pub const EMPHASIZED: Easing = Easing::CubicBezier(0.05, 0.7, 0.1, 1.0);
    /// Fast-out, very soft landing. Popular for kinetic typography.
    pub const SMOOTH: Easing = Easing::CubicBezier(0.16, 1.0, 0.3, 1.0);

    /// Evaluate the curve. `t` is clamped to `[0, 1]`; the output may overshoot for
    /// back/elastic curves.
    pub fn apply(&self, t: f64) -> f64 {
        let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        match *self {
            Easing::Linear => t,
            Easing::InQuad => t * t,
            Easing::OutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Easing::InOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
            Easing::InCubic => t * t * t,
            Easing::OutCubic => 1.0 - (1.0 - t).powi(3),
            Easing::InOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Easing::InQuart => t.powi(4),
            Easing::OutQuart => 1.0 - (1.0 - t).powi(4),
            Easing::InOutQuart => {
                if t < 0.5 {
                    8.0 * t.powi(4)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(4) / 2.0
                }
            }
            Easing::InQuint => t.powi(5),
            Easing::OutQuint => 1.0 - (1.0 - t).powi(5),
            Easing::InOutQuint => {
                if t < 0.5 {
                    16.0 * t.powi(5)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(5) / 2.0
                }
            }
            Easing::InSine => 1.0 - (t * PI / 2.0).cos(),
            Easing::OutSine => (t * PI / 2.0).sin(),
            Easing::InOutSine => -((PI * t).cos() - 1.0) / 2.0,
            Easing::InExpo => {
                if t == 0.0 {
                    0.0
                } else {
                    2f64.powf(10.0 * t - 10.0)
                }
            }
            Easing::OutExpo => {
                if t == 1.0 {
                    1.0
                } else {
                    1.0 - 2f64.powf(-10.0 * t)
                }
            }
            Easing::InOutExpo => {
                if t == 0.0 || t == 1.0 {
                    t
                } else if t < 0.5 {
                    2f64.powf(20.0 * t - 10.0) / 2.0
                } else {
                    (2.0 - 2f64.powf(-20.0 * t + 10.0)) / 2.0
                }
            }
            Easing::InCirc => 1.0 - (1.0 - t * t).max(0.0).sqrt(),
            Easing::OutCirc => (1.0 - (t - 1.0).powi(2)).max(0.0).sqrt(),
            Easing::InOutCirc => {
                if t < 0.5 {
                    (1.0 - (1.0 - (2.0 * t).powi(2)).max(0.0).sqrt()) / 2.0
                } else {
                    ((1.0 - (-2.0 * t + 2.0).powi(2)).max(0.0).sqrt() + 1.0) / 2.0
                }
            }
            Easing::InBack => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                c3 * t * t * t - c1 * t * t
            }
            Easing::OutBack => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Easing::InOutBack => {
                let c2 = 1.70158 * 1.525;
                if t < 0.5 {
                    ((2.0 * t).powi(2) * ((c2 + 1.0) * 2.0 * t - c2)) / 2.0
                } else {
                    ((2.0 * t - 2.0).powi(2) * ((c2 + 1.0) * (t * 2.0 - 2.0) + c2) + 2.0) / 2.0
                }
            }
            Easing::InElastic => {
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    let c4 = (2.0 * PI) / 3.0;
                    -(2f64.powf(10.0 * t - 10.0)) * ((t * 10.0 - 10.75) * c4).sin()
                }
            }
            Easing::OutElastic => {
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    let c4 = (2.0 * PI) / 3.0;
                    2f64.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c4).sin() + 1.0
                }
            }
            Easing::InOutElastic => {
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    let c5 = (2.0 * PI) / 4.5;
                    if t < 0.5 {
                        -(2f64.powf(20.0 * t - 10.0) * ((20.0 * t - 11.125) * c5).sin()) / 2.0
                    } else {
                        (2f64.powf(-20.0 * t + 10.0) * ((20.0 * t - 11.125) * c5).sin()) / 2.0 + 1.0
                    }
                }
            }
            Easing::InBounce => 1.0 - bounce_out(1.0 - t),
            Easing::OutBounce => bounce_out(t),
            Easing::InOutBounce => {
                if t < 0.5 {
                    (1.0 - bounce_out(1.0 - 2.0 * t)) / 2.0
                } else {
                    (1.0 + bounce_out(2.0 * t - 1.0)) / 2.0
                }
            }
            Easing::CubicBezier(x1, y1, x2, y2) => cubic_bezier(x1, y1, x2, y2, t),
            Easing::Steps(n) => {
                let n = n.max(1) as f64;
                if t >= 1.0 { 1.0 } else { (t * n).floor() / n }
            }
            Easing::Hold => {
                if t >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// The reverse curve (`1 - f(1 - t)`), e.g. `InCubic` ↔ `OutCubic`.
    pub fn reversed(self) -> Easing {
        use Easing::*;
        match self {
            InQuad => OutQuad,
            OutQuad => InQuad,
            InCubic => OutCubic,
            OutCubic => InCubic,
            InQuart => OutQuart,
            OutQuart => InQuart,
            InQuint => OutQuint,
            OutQuint => InQuint,
            InSine => OutSine,
            OutSine => InSine,
            InExpo => OutExpo,
            OutExpo => InExpo,
            InCirc => OutCirc,
            OutCirc => InCirc,
            InBack => OutBack,
            OutBack => InBack,
            InElastic => OutElastic,
            OutElastic => InElastic,
            InBounce => OutBounce,
            OutBounce => InBounce,
            CubicBezier(x1, y1, x2, y2) => CubicBezier(1.0 - x2, 1.0 - y2, 1.0 - x1, 1.0 - y1),
            other => other,
        }
    }
}

fn bounce_out(mut t: f64) -> f64 {
    let n1 = 7.5625;
    let d1 = 2.75;
    if t < 1.0 / d1 {
        n1 * t * t
    } else if t < 2.0 / d1 {
        t -= 1.5 / d1;
        n1 * t * t + 0.75
    } else if t < 2.5 / d1 {
        t -= 2.25 / d1;
        n1 * t * t + 0.9375
    } else {
        t -= 2.625 / d1;
        n1 * t * t + 0.984375
    }
}

/// Solve a CSS cubic-bezier timing function for `x`, returning `y`.
fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let sample_x = |t: f64| ((ax * t + bx) * t + cx) * t;
    let sample_y = |t: f64| ((ay * t + by) * t + cy) * t;
    let slope_x = |t: f64| (3.0 * ax * t + 2.0 * bx) * t + cx;

    // Newton-Raphson first, it converges quickly for well-behaved curves.
    let mut t = x;
    for _ in 0..8 {
        let err = sample_x(t) - x;
        if err.abs() < 1e-7 {
            return sample_y(t);
        }
        let d = slope_x(t);
        if d.abs() < 1e-6 {
            break;
        }
        t -= err / d;
    }
    // Fall back to bisection.
    let (mut lo, mut hi) = (0.0, 1.0);
    t = x;
    for _ in 0..64 {
        let v = sample_x(t);
        if (v - x).abs() < 1e-7 {
            break;
        }
        if x > v {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
    }
    sample_y(t)
}

fn normalize_name(s: &str) -> String {
    let mut n: String = s
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .collect::<String>()
        .to_ascii_lowercase();
    if n.starts_with("ease") && n.len() > 4 {
        n = n[4..].to_string();
    }
    n
}

impl FromStr for Easing {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let raw = s.trim();
        let lower = raw.to_ascii_lowercase();
        // CSS keywords.
        match lower.as_str() {
            "ease" => return Ok(Easing::EASE),
            "ease-in" => return Ok(Easing::EASE_IN),
            "ease-out" => return Ok(Easing::EASE_OUT),
            "ease-in-out" => return Ok(Easing::EASE_IN_OUT),
            "standard" => return Ok(Easing::STANDARD),
            "emphasized" => return Ok(Easing::EMPHASIZED),
            "smooth" => return Ok(Easing::SMOOTH),
            _ => {}
        }
        let call = |name: &str| -> Option<Vec<f64>> {
            let open = lower.find('(')?;
            let fn_name: String = lower[..open]
                .chars()
                .filter(|c| !matches!(c, '-' | '_' | ' '))
                .collect();
            if fn_name != name {
                return None;
            }
            let inner = lower[open + 1..].trim_end().strip_suffix(')')?;
            inner
                .split(',')
                .map(|p| p.trim().parse::<f64>().ok())
                .collect()
        };
        if let Some(v) = call("cubicbezier") {
            if v.len() == 4 {
                return Ok(Easing::CubicBezier(v[0], v[1], v[2], v[3]));
            }
            return Err(format!("cubic-bezier needs 4 numbers: {raw:?}"));
        }
        if let Some(v) = call("steps") {
            if v.len() == 1 && v[0] >= 1.0 {
                return Ok(Easing::Steps(v[0] as u32));
            }
            return Err(format!("steps needs one positive integer: {raw:?}"));
        }
        let n = normalize_name(raw);
        NAMED
            .iter()
            .find(|(name, _)| *name == n)
            .map(|(_, e)| *e)
            .ok_or_else(|| format!("unknown easing {raw:?}"))
    }
}

impl fmt::Display for Easing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Easing::CubicBezier(a, b, c, d) => write!(f, "cubic-bezier({a}, {b}, {c}, {d})"),
            Easing::Steps(n) => write!(f, "steps({n})"),
            Easing::Linear => f.write_str("linear"),
            Easing::Hold => f.write_str("hold"),
            other => {
                let name = NAMED
                    .iter()
                    .find(|(_, e)| e == other)
                    .map(|(n, _)| *n)
                    .unwrap_or("linear");
                // inoutcubic -> easeInOutCubic
                let mut out = String::from("ease");
                let mut rest = name;
                for prefix in ["inout", "in", "out"] {
                    if let Some(r) = rest.strip_prefix(prefix) {
                        out.push_str(match prefix {
                            "inout" => "InOut",
                            "in" => "In",
                            _ => "Out",
                        });
                        rest = r;
                        break;
                    }
                }
                let mut chars = rest.chars();
                if let Some(c) = chars.next() {
                    out.push(c.to_ascii_uppercase());
                    out.push_str(chars.as_str());
                }
                f.write_str(&out)
            }
        }
    }
}

impl Serialize for Easing {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Easing {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Str(String),
            Bezier([f64; 4]),
        }
        match Repr::deserialize(d)? {
            Repr::Str(s) => s.parse().map_err(serde::de::Error::custom),
            Repr::Bezier([a, b, c, e]) => Ok(Easing::CubicBezier(a, b, c, e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints() {
        for (_, e) in NAMED {
            if *e == Easing::Hold {
                continue;
            }
            assert!(e.apply(0.0).abs() < 1e-9, "{e:?} at 0");
            assert!((e.apply(1.0) - 1.0).abs() < 1e-9, "{e:?} at 1");
        }
    }

    #[test]
    fn bezier_matches_linear() {
        let e = Easing::CubicBezier(0.0, 0.0, 1.0, 1.0);
        for i in 0..=10 {
            let t = i as f64 / 10.0;
            assert!((e.apply(t) - t).abs() < 1e-5);
        }
    }

    #[test]
    fn parse_names() {
        assert_eq!("easeOutCubic".parse::<Easing>().unwrap(), Easing::OutCubic);
        assert_eq!("out-cubic".parse::<Easing>().unwrap(), Easing::OutCubic);
        assert_eq!(
            "ease-in-out".parse::<Easing>().unwrap(),
            Easing::EASE_IN_OUT
        );
        assert_eq!(
            "cubic-bezier(0.4, 0, 0.2, 1)".parse::<Easing>().unwrap(),
            Easing::STANDARD
        );
        assert_eq!("steps(4)".parse::<Easing>().unwrap(), Easing::Steps(4));
        assert!("nope".parse::<Easing>().is_err());
    }

    #[test]
    fn display_roundtrip() {
        for (_, e) in NAMED {
            let s = e.to_string();
            assert_eq!(s.parse::<Easing>().unwrap(), *e, "{s}");
        }
    }

    #[test]
    fn steps() {
        let e = Easing::Steps(4);
        assert_eq!(e.apply(0.3), 0.25);
        assert_eq!(e.apply(1.0), 1.0);
    }
}
