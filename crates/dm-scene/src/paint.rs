//! Fills and strokes: solid colors and gradients.

use dm_core::{Color, Vec2};
use serde::{Deserialize, Deserializer};

/// A gradient color stop. `offset` is `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, Deserialize)]
pub struct Stop {
    pub offset: f64,
    pub color: Color,
}

/// How a shape or text is painted.
///
/// Gradient coordinates are relative to the painted content's bounding box:
/// `(0, 0)` is the top-left corner and `(1, 1)` the bottom-right.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    Linear {
        start: Vec2,
        end: Vec2,
        stops: Vec<Stop>,
    },
    Radial {
        center: Vec2,
        /// Relative to the larger side of the bounding box.
        radius: f64,
        stops: Vec<Stop>,
    },
    Sweep {
        center: Vec2,
        /// Degrees.
        start_angle: f64,
        stops: Vec<Stop>,
    },
}

impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Paint::Solid(c)
    }
}

impl From<&str> for Paint {
    /// Parse a CSS-like color string. Invalid strings become magenta so mistakes are visible.
    fn from(s: &str) -> Self {
        Paint::Solid(s.parse().unwrap_or(Color::rgb(255, 0, 255)))
    }
}

fn even_stops(colors: impl IntoIterator<Item = Color>) -> Vec<Stop> {
    let colors: Vec<Color> = colors.into_iter().collect();
    let n = colors.len();
    colors
        .into_iter()
        .enumerate()
        .map(|(i, color)| Stop {
            offset: if n <= 1 {
                0.0
            } else {
                i as f64 / (n - 1) as f64
            },
            color,
        })
        .collect()
}

impl Paint {
    /// CSS-style linear gradient: `angle` in degrees (0 = towards the top, 90 = towards the
    /// right) with evenly spaced colors.
    pub fn linear(angle_deg: f64, colors: impl IntoIterator<Item = Color>) -> Paint {
        let a = angle_deg.to_radians();
        let dir = Vec2::new(a.sin(), -a.cos());
        let k = (a.sin().abs() + a.cos().abs()) * 0.5;
        let c = Vec2::HALF;
        Paint::Linear {
            start: c - dir * k,
            end: c + dir * k,
            stops: even_stops(colors),
        }
    }

    /// Linear gradient between two relative points with explicit stops `(offset, color)`.
    pub fn linear_stops(start: Vec2, end: Vec2, stops: &[(f64, Color)]) -> Paint {
        Paint::Linear {
            start,
            end,
            stops: stops
                .iter()
                .map(|&(offset, color)| Stop { offset, color })
                .collect(),
        }
    }

    /// Radial gradient from the centre outwards with evenly spaced colors.
    pub fn radial(colors: impl IntoIterator<Item = Color>) -> Paint {
        Paint::Radial {
            center: Vec2::HALF,
            radius: 0.5,
            stops: even_stops(colors),
        }
    }

    /// Radial gradient with explicit centre (relative), radius (relative) and stops.
    pub fn radial_stops(center: Vec2, radius: f64, stops: &[(f64, Color)]) -> Paint {
        Paint::Radial {
            center,
            radius,
            stops: stops
                .iter()
                .map(|&(offset, color)| Stop { offset, color })
                .collect(),
        }
    }

    /// Conic / angular gradient around the centre.
    pub fn sweep(start_angle: f64, colors: impl IntoIterator<Item = Color>) -> Paint {
        Paint::Sweep {
            center: Vec2::HALF,
            start_angle,
            stops: even_stops(colors),
        }
    }

    /// Multiply every color's alpha by `o`.
    pub fn with_opacity(&self, o: f64) -> Paint {
        if (o - 1.0).abs() < f64::EPSILON {
            return self.clone();
        }
        let fade = |stops: &[Stop]| -> Vec<Stop> {
            stops
                .iter()
                .map(|s| Stop {
                    offset: s.offset,
                    color: s.color.fade(o),
                })
                .collect()
        };
        match self {
            Paint::Solid(c) => Paint::Solid(c.fade(o)),
            Paint::Linear { start, end, stops } => Paint::Linear {
                start: *start,
                end: *end,
                stops: fade(stops),
            },
            Paint::Radial {
                center,
                radius,
                stops,
            } => Paint::Radial {
                center: *center,
                radius: *radius,
                stops: fade(stops),
            },
            Paint::Sweep {
                center,
                start_angle,
                stops,
            } => Paint::Sweep {
                center: *center,
                start_angle: *start_angle,
                stops: fade(stops),
            },
        }
    }

    /// True if nothing would be drawn.
    pub fn is_invisible(&self) -> bool {
        match self {
            Paint::Solid(c) => c.a <= 0.0,
            Paint::Linear { stops, .. }
            | Paint::Radial { stops, .. }
            | Paint::Sweep { stops, .. } => stops.iter().all(|s| s.color.a <= 0.0),
        }
    }
}

impl<'de> Deserialize<'de> for Paint {
    /// Accepts `"#ff0000"`, `{ "linear": { "angle": 90, "colors": [..] } }`,
    /// `{ "linear": { "from": [0,0], "to": [1,1], "stops": [[0, "#fff"], [1, "#000"]] } }`,
    /// `{ "radial": { "colors": [..], "center": [0.5, 0.5], "radius": 0.5 } }` and
    /// `{ "sweep": { "colors": [..], "angle": 0 } }`.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Grad {
            #[serde(default)]
            angle: Option<f64>,
            #[serde(default)]
            colors: Option<Vec<Color>>,
            #[serde(default)]
            stops: Option<Vec<(f64, Color)>>,
            #[serde(default)]
            from: Option<Vec2>,
            #[serde(default)]
            to: Option<Vec2>,
            #[serde(default)]
            center: Option<Vec2>,
            #[serde(default)]
            radius: Option<f64>,
        }
        impl Grad {
            fn stops(&self) -> Result<Vec<Stop>, String> {
                if let Some(s) = &self.stops {
                    return Ok(s
                        .iter()
                        .map(|&(offset, color)| Stop { offset, color })
                        .collect());
                }
                if let Some(c) = &self.colors {
                    return Ok(even_stops(c.iter().copied()));
                }
                Err("gradient needs `colors` or `stops`".into())
            }
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Solid(Color),
            Linear { linear: Grad },
            Radial { radial: Grad },
            Sweep { sweep: Grad },
        }
        let err = serde::de::Error::custom;
        Ok(match Repr::deserialize(d)? {
            Repr::Solid(c) => Paint::Solid(c),
            Repr::Linear { linear: g } => {
                let stops = g.stops().map_err(err)?;
                match (g.from, g.to) {
                    (Some(start), Some(end)) => Paint::Linear { start, end, stops },
                    _ => {
                        let mut p = Paint::linear(g.angle.unwrap_or(180.0), []);
                        if let Paint::Linear { stops: s, .. } = &mut p {
                            *s = stops;
                        }
                        p
                    }
                }
            }
            Repr::Radial { radial: g } => Paint::Radial {
                stops: g.stops().map_err(err)?,
                center: g.center.unwrap_or(Vec2::HALF),
                radius: g.radius.unwrap_or(0.5),
            },
            Repr::Sweep { sweep: g } => Paint::Sweep {
                stops: g.stops().map_err(err)?,
                center: g.center.unwrap_or(Vec2::HALF),
                start_angle: g.angle.unwrap_or(0.0),
            },
        })
    }
}

/// Shape of stroke ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineCap {
    Butt,
    #[default]
    Round,
    Square,
}

/// Shape of stroke corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// An outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f64,
    /// Dash pattern and phase.
    pub dash: Option<(Vec<f64>, f64)>,
}

impl Stroke {
    pub fn new(paint: Paint, width: f64) -> Self {
        Stroke {
            paint,
            width,
            cap: LineCap::default(),
            join: LineJoin::default(),
            miter_limit: 4.0,
            dash: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_paints() {
        let p: Paint = serde_json::from_str("\"#ff0000\"").unwrap();
        assert!(matches!(p, Paint::Solid(_)));
        let p: Paint =
            serde_json::from_str(r##"{"linear": {"angle": 90, "colors": ["#000", "#fff"]}}"##)
                .unwrap();
        match p {
            Paint::Linear { start, end, stops } => {
                assert!(start.x < end.x);
                assert_eq!(stops.len(), 2);
            }
            _ => panic!("expected linear"),
        }
        let p: Paint =
            serde_json::from_str(r##"{"radial": {"stops": [[0, "#000"], [1, "#fff"]]}}"##).unwrap();
        assert!(matches!(p, Paint::Radial { .. }));
    }

    #[test]
    fn linear_angle_directions() {
        if let Paint::Linear { start, end, .. } = Paint::linear(180.0, [Color::BLACK]) {
            assert!(start.y < end.y, "180deg goes top to bottom");
        }
    }
}
