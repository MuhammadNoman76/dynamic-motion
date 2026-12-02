//! Vector shapes.

use crate::node::{Content, Node};
use crate::paint::{Paint, Stroke};
use dm_core::{Color, Vec2};
use kurbo::{BezPath, Shape};
use std::f64::consts::PI;
use std::sync::Arc;

/// Geometry of a shape. Built-in primitives are centred on their local origin.
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    Rect {
        width: f64,
        height: f64,
        radius: f64,
    },
    Ellipse {
        width: f64,
        height: f64,
    },
    Polygon {
        points: Vec<Vec2>,
        closed: bool,
    },
    RegularPolygon {
        sides: u32,
        radius: f64,
    },
    Star {
        points: u32,
        inner: f64,
        outer: f64,
    },
    /// Open circular arc. Angles in degrees, `0` = 12 o'clock, clockwise.
    Arc {
        radius: f64,
        start: f64,
        sweep: f64,
    },
    Path(Arc<BezPath>),
}

const TOLERANCE: f64 = 0.05;

impl Geometry {
    /// Convert to a Bézier path in local coordinates.
    pub fn to_path(&self) -> BezPath {
        match self {
            Geometry::Rect {
                width,
                height,
                radius,
            } => {
                let (w, h) = (width.max(0.0), height.max(0.0));
                let r = radius.max(0.0).min(w / 2.0).min(h / 2.0);
                let rect = kurbo::Rect::new(-w / 2.0, -h / 2.0, w / 2.0, h / 2.0);
                if r > 0.0 {
                    rect.to_rounded_rect(r).to_path(TOLERANCE)
                } else {
                    rect.to_path(TOLERANCE)
                }
            }
            Geometry::Ellipse { width, height } => {
                // Start at 12 o'clock and go clockwise so trims behave like progress rings.
                let mut p = arc_path(
                    width.max(0.0) / 2.0,
                    height.max(0.0) / 2.0,
                    -PI / 2.0,
                    2.0 * PI,
                );
                p.close_path();
                p
            }
            Geometry::Polygon { points, closed } => {
                let mut p = BezPath::new();
                for (i, pt) in points.iter().enumerate() {
                    if i == 0 {
                        p.move_to((pt.x, pt.y));
                    } else {
                        p.line_to((pt.x, pt.y));
                    }
                }
                if *closed && points.len() > 2 {
                    p.close_path();
                }
                p
            }
            Geometry::RegularPolygon { sides, radius } => {
                let n = (*sides).max(3);
                let pts = (0..n)
                    .map(|i| {
                        let a = -PI / 2.0 + i as f64 * 2.0 * PI / n as f64;
                        Vec2::new(a.cos() * radius, a.sin() * radius)
                    })
                    .collect();
                Geometry::Polygon {
                    points: pts,
                    closed: true,
                }
                .to_path()
            }
            Geometry::Star {
                points,
                inner,
                outer,
            } => {
                let n = (*points).max(2) * 2;
                let pts = (0..n)
                    .map(|i| {
                        let r = if i % 2 == 0 { *outer } else { *inner };
                        let a = -PI / 2.0 + i as f64 * PI / (n / 2) as f64;
                        Vec2::new(a.cos() * r, a.sin() * r)
                    })
                    .collect();
                Geometry::Polygon {
                    points: pts,
                    closed: true,
                }
                .to_path()
            }
            Geometry::Arc {
                radius,
                start,
                sweep,
            } => {
                if sweep.abs() < 1e-6 {
                    return BezPath::new();
                }
                arc_path(
                    *radius,
                    *radius,
                    (start - 90.0).to_radians(),
                    sweep.to_radians(),
                )
            }
            Geometry::Path(p) => (**p).clone(),
        }
    }
}

fn arc_path(rx: f64, ry: f64, start: f64, sweep: f64) -> BezPath {
    let arc = kurbo::Arc::new((0.0, 0.0), (rx, ry), start, sweep, 0.0);
    let mut p = BezPath::new();
    for el in arc.path_elements(TOLERANCE) {
        p.push(el);
    }
    p
}

/// Trim-path settings (fractions of total path length).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trim {
    pub start: f64,
    pub end: f64,
    pub offset: f64,
}

impl Default for Trim {
    fn default() -> Self {
        Trim {
            start: 0.0,
            end: 1.0,
            offset: 0.0,
        }
    }
}

impl Trim {
    pub fn is_full(&self) -> bool {
        self.start <= 0.0 && self.end >= 1.0
    }
}

/// A filled and/or stroked vector shape.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeNode {
    pub geometry: Geometry,
    pub fill: Option<Paint>,
    pub stroke: Option<Stroke>,
    pub trim: Trim,
}

fn shape(geometry: Geometry, fill: Option<Paint>, stroke: Option<Stroke>) -> Node {
    Node::new(Content::Shape(Box::new(ShapeNode {
        geometry,
        fill,
        stroke,
        trim: Trim::default(),
    })))
}

/// A `w × h` rectangle centred on its position (white by default).
pub fn rect(w: f64, h: f64) -> Node {
    shape(
        Geometry::Rect {
            width: w,
            height: h,
            radius: 0.0,
        },
        Some(Color::WHITE.into()),
        None,
    )
}

/// A rectangle with rounded corners.
pub fn rounded_rect(w: f64, h: f64, radius: f64) -> Node {
    rect(w, h).radius(radius)
}

/// A circle of radius `r` centred on its position.
pub fn circle(r: f64) -> Node {
    ellipse(r * 2.0, r * 2.0)
}

/// An ellipse with the given width and height, centred on its position.
pub fn ellipse(w: f64, h: f64) -> Node {
    shape(
        Geometry::Ellipse {
            width: w,
            height: h,
        },
        Some(Color::WHITE.into()),
        None,
    )
}

/// A straight line in local coordinates (stroked white, 4px).
pub fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Node {
    shape(
        Geometry::Polygon {
            points: vec![Vec2::new(x1, y1), Vec2::new(x2, y2)],
            closed: false,
        },
        None,
        Some(Stroke::new(Color::WHITE.into(), 4.0)),
    )
}

/// A closed polygon through `points` (local coordinates).
pub fn polygon(points: impl IntoIterator<Item = Vec2>) -> Node {
    shape(
        Geometry::Polygon {
            points: points.into_iter().collect(),
            closed: true,
        },
        Some(Color::WHITE.into()),
        None,
    )
}

/// An open polyline through `points` (stroked white, 4px).
pub fn polyline(points: impl IntoIterator<Item = Vec2>) -> Node {
    shape(
        Geometry::Polygon {
            points: points.into_iter().collect(),
            closed: false,
        },
        None,
        Some(Stroke::new(Color::WHITE.into(), 4.0)),
    )
}

/// A regular polygon (triangle, hexagon, ...) with its first vertex at the top.
pub fn regular_polygon(sides: u32, radius: f64) -> Node {
    shape(
        Geometry::RegularPolygon { sides, radius },
        Some(Color::WHITE.into()),
        None,
    )
}

/// A star with `points` tips.
pub fn star(points: u32, inner_radius: f64, outer_radius: f64) -> Node {
    shape(
        Geometry::Star {
            points,
            inner: inner_radius,
            outer: outer_radius,
        },
        Some(Color::WHITE.into()),
        None,
    )
}

/// An open arc (stroked white, 8px). Angles in degrees, `0` = 12 o'clock, clockwise.
/// Perfect for progress rings: `arc(100.0, 0.0, 360.0 * progress)`.
pub fn arc(radius: f64, start_deg: f64, sweep_deg: f64) -> Node {
    shape(
        Geometry::Arc {
            radius,
            start: start_deg,
            sweep: sweep_deg,
        },
        None,
        Some(Stroke::new(Color::WHITE.into(), 8.0)),
    )
}

/// An SVG path (`d` attribute syntax), drawn in its own coordinates.
///
/// # Panics
/// Panics if the path data is invalid; see [`try_path`].
pub fn path(svg: &str) -> Node {
    try_path(svg).unwrap_or_else(|e| panic!("invalid SVG path data: {e}"))
}

/// Fallible [`path`].
pub fn try_path(svg: &str) -> Result<Node, String> {
    let p = BezPath::from_svg(svg).map_err(|e| e.to_string())?;
    Ok(shape(
        Geometry::Path(Arc::new(p)),
        Some(Color::WHITE.into()),
        None,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::ParamCurve;

    #[test]
    fn rect_is_centered() {
        let p = Geometry::Rect {
            width: 100.0,
            height: 50.0,
            radius: 0.0,
        }
        .to_path();
        let b = p.bounding_box();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (-50.0, -25.0, 50.0, 25.0));
    }

    #[test]
    fn ellipse_starts_at_top() {
        let p = Geometry::Ellipse {
            width: 100.0,
            height: 100.0,
        }
        .to_path();
        let first = p.segments().next().unwrap().start();
        assert!(
            first.x.abs() < 1e-6 && (first.y + 50.0).abs() < 1e-6,
            "{first:?}"
        );
    }

    #[test]
    fn arc_starts_at_top() {
        let p = Geometry::Arc {
            radius: 10.0,
            start: 0.0,
            sweep: 90.0,
        }
        .to_path();
        let first = p.segments().next().unwrap().start();
        assert!(
            first.x.abs() < 1e-6 && (first.y + 10.0).abs() < 1e-6,
            "{first:?}"
        );
    }

    #[test]
    fn svg_path() {
        assert!(try_path("M0 0 L10 10 Z").is_ok());
        assert!(try_path("not a path").is_err());
    }
}
