//! Conversions between scene types and tiny-skia types.

use dm_core::Color;
use dm_scene::{BlendMode, LineCap, LineJoin, Paint, Stop, Stroke};
use kurbo::{BezPath, PathEl};
use tiny_skia as sk;

pub fn color(c: Color) -> sk::Color {
    sk::Color::from_rgba(
        c.r.clamp(0.0, 1.0),
        c.g.clamp(0.0, 1.0),
        c.b.clamp(0.0, 1.0),
        c.a.clamp(0.0, 1.0),
    )
    .unwrap_or(sk::Color::TRANSPARENT)
}

pub fn blend(b: BlendMode) -> sk::BlendMode {
    match b {
        BlendMode::Normal => sk::BlendMode::SourceOver,
        BlendMode::Multiply => sk::BlendMode::Multiply,
        BlendMode::Screen => sk::BlendMode::Screen,
        BlendMode::Overlay => sk::BlendMode::Overlay,
        BlendMode::Darken => sk::BlendMode::Darken,
        BlendMode::Lighten => sk::BlendMode::Lighten,
        BlendMode::ColorDodge => sk::BlendMode::ColorDodge,
        BlendMode::ColorBurn => sk::BlendMode::ColorBurn,
        BlendMode::HardLight => sk::BlendMode::HardLight,
        BlendMode::SoftLight => sk::BlendMode::SoftLight,
        BlendMode::Difference => sk::BlendMode::Difference,
        BlendMode::Exclusion => sk::BlendMode::Exclusion,
        BlendMode::Hue => sk::BlendMode::Hue,
        BlendMode::Saturation => sk::BlendMode::Saturation,
        BlendMode::Color => sk::BlendMode::Color,
        BlendMode::Luminosity => sk::BlendMode::Luminosity,
        BlendMode::Add => sk::BlendMode::Plus,
    }
}

pub fn path(p: &BezPath) -> Option<sk::Path> {
    let mut pb = sk::PathBuilder::new();
    for el in p.elements() {
        match *el {
            PathEl::MoveTo(a) => pb.move_to(a.x as f32, a.y as f32),
            PathEl::LineTo(a) => pb.line_to(a.x as f32, a.y as f32),
            PathEl::QuadTo(a, b) => pb.quad_to(a.x as f32, a.y as f32, b.x as f32, b.y as f32),
            PathEl::CurveTo(a, b, c) => pb.cubic_to(
                a.x as f32, a.y as f32, b.x as f32, b.y as f32, c.x as f32, c.y as f32,
            ),
            PathEl::ClosePath => pb.close(),
        }
    }
    pb.finish()
}

fn stops(s: &[Stop], opacity: f64) -> Vec<sk::GradientStop> {
    s.iter()
        .map(|st| {
            sk::GradientStop::new(
                st.offset.clamp(0.0, 1.0) as f32,
                color(st.color.fade(opacity)),
            )
        })
        .collect()
}

/// Build a shader for `paint` with gradient coordinates relative to `bounds`.
pub fn shader(paint: &Paint, bounds: kurbo::Rect, opacity: f64) -> Option<sk::Shader<'static>> {
    let w = bounds.width().max(1e-3);
    let h = bounds.height().max(1e-3);
    let rel = |v: dm_core::Vec2| {
        sk::Point::from_xy((bounds.x0 + v.x * w) as f32, (bounds.y0 + v.y * h) as f32)
    };
    match paint {
        Paint::Solid(c) => {
            let c = c.fade(opacity);
            if c.a <= 0.0 {
                return None;
            }
            Some(sk::Shader::SolidColor(color(c)))
        }
        Paint::Linear {
            start,
            end,
            stops: s,
        } => {
            let (a, b) = (rel(*start), rel(*end));
            sk::LinearGradient::new(
                a,
                b,
                stops(s, opacity),
                sk::SpreadMode::Pad,
                sk::Transform::identity(),
            )
            .or_else(|| {
                s.first()
                    .map(|st| sk::Shader::SolidColor(color(st.color.fade(opacity))))
            })
        }
        Paint::Radial {
            center,
            radius,
            stops: s,
        } => {
            let c = rel(*center);
            let r = (*radius * w.max(h)).max(1e-3) as f32;
            sk::RadialGradient::new(
                c,
                0.0,
                c,
                r,
                stops(s, opacity),
                sk::SpreadMode::Pad,
                sk::Transform::identity(),
            )
            .or_else(|| {
                s.first()
                    .map(|st| sk::Shader::SolidColor(color(st.color.fade(opacity))))
            })
        }
        Paint::Sweep {
            center,
            start_angle,
            stops: s,
        } => {
            let c = rel(*center);
            // Rotate so that 0° points up like the rest of the API.
            let ts = sk::Transform::from_rotate_at((*start_angle - 90.0) as f32, c.x, c.y);
            sk::SweepGradient::new(c, 0.0, 360.0, stops(s, opacity), sk::SpreadMode::Pad, ts)
                .or_else(|| {
                    s.first()
                        .map(|st| sk::Shader::SolidColor(color(st.color.fade(opacity))))
                })
        }
    }
}

pub fn sk_paint(shader: sk::Shader<'_>, blend_mode: sk::BlendMode) -> sk::Paint<'_> {
    sk::Paint {
        shader,
        blend_mode,
        anti_alias: true,
        ..Default::default()
    }
}

pub fn stroke(s: &Stroke) -> sk::Stroke {
    sk::Stroke {
        width: s.width.max(0.0) as f32,
        miter_limit: s.miter_limit as f32,
        line_cap: match s.cap {
            LineCap::Butt => sk::LineCap::Butt,
            LineCap::Round => sk::LineCap::Round,
            LineCap::Square => sk::LineCap::Square,
        },
        line_join: match s.join {
            LineJoin::Miter => sk::LineJoin::Miter,
            LineJoin::Round => sk::LineJoin::Round,
            LineJoin::Bevel => sk::LineJoin::Bevel,
        },
        dash: s.dash.as_ref().and_then(|(arr, off)| {
            let mut v: Vec<f32> = arr.iter().map(|x| x.max(0.0) as f32).collect();
            if v.len() % 2 == 1 {
                v.extend(v.clone());
            }
            sk::StrokeDash::new(v, *off as f32)
        }),
    }
}

/// Map a local rect through a transform and return the axis-aligned bounds.
pub fn map_rect(ts: sk::Transform, r: kurbo::Rect) -> kurbo::Rect {
    let mut pts = [
        sk::Point::from_xy(r.x0 as f32, r.y0 as f32),
        sk::Point::from_xy(r.x1 as f32, r.y0 as f32),
        sk::Point::from_xy(r.x0 as f32, r.y1 as f32),
        sk::Point::from_xy(r.x1 as f32, r.y1 as f32),
    ];
    ts.map_points(&mut pts);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pts {
        x0 = x0.min(p.x as f64);
        y0 = y0.min(p.y as f64);
        x1 = x1.max(p.x as f64);
        y1 = y1.max(p.y as f64);
    }
    kurbo::Rect::new(x0, y0, x1, y1)
}

/// Approximate uniform scale factor of a transform.
pub fn scale_of(ts: sk::Transform) -> f64 {
    let det = (ts.sx * ts.sy - ts.kx * ts.ky) as f64;
    det.abs().sqrt()
}
