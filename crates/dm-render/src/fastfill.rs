//! Fast gradient fills.
//!
//! tiny-skia evaluates gradients in a floating-point pipeline. Motion design leans on large
//! soft gradients, so we rasterize the coverage with tiny-skia (fast, anti-aliased) and
//! shade it ourselves with a precomputed color ramp, integer blending and ordered
//! dithering (which also removes visible banding in dark gradients after video encoding).

use dm_core::Vec2;
use dm_scene::{Paint, Stop};
use rayon::prelude::*;
use tiny_skia as sk;

const LUT: usize = 512;

/// 4×4 Bayer matrix scaled to 0..=240 in steps of 16 (8.8 fixed point dither offsets).
const BAYER: [[u32; 4]; 4] = [
    [0, 128, 32, 160],
    [192, 64, 224, 96],
    [48, 176, 16, 144],
    [240, 112, 208, 80],
];

enum Kind {
    /// `t = a*x + b*y + c` in device space.
    Linear { a: f64, b: f64, c: f64 },
    /// Local point = inverse transform of device point; `t = |p - center| / radius`.
    Radial {
        inv: sk::Transform,
        center: Vec2,
        radius: f64,
    },
    Sweep {
        inv: sk::Transform,
        center: Vec2,
        start: f64,
    },
}

/// Premultiplied ramp in 8.8 fixed point.
fn ramp(stops: &[Stop], opacity: f64) -> Vec<[u32; 4]> {
    let mut s: Vec<Stop> = stops.to_vec();
    s.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    (0..LUT)
        .map(|i| {
            let t = i as f64 / (LUT - 1) as f64;
            let c = if t <= s[0].offset {
                s[0].color
            } else if t >= s[s.len() - 1].offset {
                s[s.len() - 1].color
            } else {
                let k = s
                    .windows(2)
                    .position(|w| t >= w[0].offset && t <= w[1].offset)
                    .unwrap_or(0);
                let (a, b) = (&s[k], &s[k + 1]);
                let span = (b.offset - a.offset).max(1e-9);
                a.color.mix_srgb(b.color, (t - a.offset) / span)
            };
            let a = (c.a as f64 * opacity).clamp(0.0, 1.0);
            let f = |v: f32| ((v as f64).clamp(0.0, 1.0) * a * 255.0 * 256.0) as u32;
            [f(c.r), f(c.g), f(c.b), (a * 255.0 * 256.0) as u32]
        })
        .collect()
}

/// Fill `path` (local coordinates, drawn with `ts`) with a gradient `paint` laid out over
/// `bounds`. Returns `false` if the combination is not supported, so the caller can fall
/// back to tiny-skia.
pub fn fill_gradient(
    target: &mut sk::Pixmap,
    path: &sk::Path,
    paint: &Paint,
    bounds: kurbo::Rect,
    opacity: f64,
    ts: sk::Transform,
    blend: sk::BlendMode,
) -> bool {
    let mode = match blend {
        sk::BlendMode::SourceOver => 0,
        sk::BlendMode::Screen => 1,
        sk::BlendMode::Plus => 2,
        _ => return false,
    };
    let Some(inv) = ts.invert() else {
        return false;
    };
    let w = bounds.width().max(1e-3);
    let h = bounds.height().max(1e-3);
    let rel = |v: Vec2| Vec2::new(bounds.x0 + v.x * w, bounds.y0 + v.y * h);
    let (kind, stops) = match paint {
        Paint::Linear { start, end, stops } => {
            let (p0, p1) = (rel(*start), rel(*end));
            let d = p1 - p0;
            let len2 = d.dot(d);
            if len2 < 1e-12 {
                return false;
            }
            // t(local) = dot(l - p0, d) / len2, l = inv * device.
            let (ia, ib, ic, id, ie, iff) = (
                inv.sx as f64,
                inv.ky as f64,
                inv.kx as f64,
                inv.sy as f64,
                inv.tx as f64,
                inv.ty as f64,
            );
            // l.x = ia*x + ic*y + ie ; l.y = ib*x + id*y + iff
            let a = (ia * d.x + ib * d.y) / len2;
            let b = (ic * d.x + id * d.y) / len2;
            let c = ((ie - p0.x) * d.x + (iff - p0.y) * d.y) / len2;
            (Kind::Linear { a, b, c }, stops)
        }
        Paint::Radial {
            center,
            radius,
            stops,
        } => {
            let r = (*radius * w.max(h)).max(1e-3);
            (
                Kind::Radial {
                    inv,
                    center: rel(*center),
                    radius: r,
                },
                stops,
            )
        }
        Paint::Sweep {
            center,
            start_angle,
            stops,
        } => (
            Kind::Sweep {
                inv,
                center: rel(*center),
                start: start_angle.to_radians(),
            },
            stops,
        ),
        Paint::Solid(_) => return false,
    };
    if stops.is_empty() {
        return true;
    }
    let lut = ramp(stops, opacity);

    // Device bounds of the path, clipped to the target.
    let Some(dev) = path.clone().transform(ts).map(|p| p.bounds()) else {
        return true;
    };
    let x0 = (dev.left().floor() as i64).max(0);
    let y0 = (dev.top().floor() as i64).max(0);
    let x1 = (dev.right().ceil() as i64).min(target.width() as i64);
    let y1 = (dev.bottom().ceil() as i64).min(target.height() as i64);
    if x1 <= x0 || y1 <= y0 {
        return true;
    }
    let (bw, bh) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let Some(mut mask) = sk::Mask::new(bw, bh) else {
        return true;
    };
    mask.fill_path(
        path,
        sk::FillRule::Winding,
        true,
        ts.post_translate(-x0 as f32, -y0 as f32),
    );
    let cov = mask.data();
    let tw = target.width() as usize;
    let (x0, y0, bw) = (x0 as usize, y0 as usize, bw as usize);
    let data = target.data_mut();
    let rows = &mut data[y0 * tw * 4..(y0 + bh as usize) * tw * 4];
    rows.par_chunks_mut(tw * 4)
        .enumerate()
        .for_each(|(ry, row)| {
            let y = (y0 + ry) as f64 + 0.5;
            let mrow = &cov[ry * bw..(ry + 1) * bw];
            let dither = &BAYER[(y0 + ry) & 3];
            for (mx, &m) in mrow.iter().enumerate() {
                if m == 0 {
                    continue;
                }
                let px = x0 + mx;
                let x = px as f64 + 0.5;
                let t = match &kind {
                    Kind::Linear { a, b, c } => a * x + b * y + c,
                    Kind::Radial {
                        inv,
                        center,
                        radius,
                    } => {
                        let lx = inv.sx as f64 * x + inv.kx as f64 * y + inv.tx as f64 - center.x;
                        let ly = inv.ky as f64 * x + inv.sy as f64 * y + inv.ty as f64 - center.y;
                        (lx * lx + ly * ly).sqrt() / radius
                    }
                    Kind::Sweep { inv, center, start } => {
                        let lx = inv.sx as f64 * x + inv.kx as f64 * y + inv.tx as f64 - center.x;
                        let ly = inv.ky as f64 * x + inv.sy as f64 * y + inv.ty as f64 - center.y;
                        let ang = ly.atan2(lx) + std::f64::consts::FRAC_PI_2 - start;
                        (ang / std::f64::consts::TAU).rem_euclid(1.0)
                    }
                };
                let idx = ((t.clamp(0.0, 1.0)) * (LUT - 1) as f64 + 0.5) as usize;
                let c = &lut[idx];
                let d = dither[px & 3];
                let m = m as u32;
                // Source with coverage, rounded with dither (8.8 -> 8 bit).
                let s = |v: u32| ((v * m / 255) + d) >> 8;
                let (sr, sg, sb, sa) = (s(c[0]), s(c[1]), s(c[2]), s(c[3]));
                let o = &mut row[px * 4..px * 4 + 4];
                match mode {
                    0 => {
                        let inv_a = 255 - sa.min(255);
                        o[0] = (sr + (o[0] as u32 * inv_a + 127) / 255).min(255) as u8;
                        o[1] = (sg + (o[1] as u32 * inv_a + 127) / 255).min(255) as u8;
                        o[2] = (sb + (o[2] as u32 * inv_a + 127) / 255).min(255) as u8;
                        o[3] = (sa + (o[3] as u32 * inv_a + 127) / 255).min(255) as u8;
                    }
                    1 => {
                        let scr = |s: u32, d: u8| {
                            let d = d as u32;
                            (s + d - (s * d + 127) / 255).min(255) as u8
                        };
                        o[0] = scr(sr, o[0]);
                        o[1] = scr(sg, o[1]);
                        o[2] = scr(sb, o[2]);
                        o[3] = scr(sa, o[3]);
                    }
                    _ => {
                        o[0] = (o[0] as u32 + sr).min(255) as u8;
                        o[1] = (o[1] as u32 + sg).min(255) as u8;
                        o[2] = (o[2] as u32 + sb).min(255) as u8;
                        o[3] = (o[3] as u32 + sa).min(255) as u8;
                    }
                }
            }
        });
    true
}
