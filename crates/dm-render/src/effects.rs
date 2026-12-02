//! Pixel effects on premultiplied RGBA layers: gaussian blur, shadows, glows, color grading.

use dm_core::Color;
use dm_scene::ColorAdjust;
use rayon::prelude::*;
use tiny_skia as sk;

/// Box sizes approximating a gaussian with three box-blur passes.
fn boxes_for_gauss(sigma: f64) -> [usize; 3] {
    let n = 3.0;
    let w_ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = w_ideal.floor() as i64;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wl = wl.max(1);
    let wu = wl + 2;
    let wlf = wl as f64;
    let m_ideal =
        (12.0 * sigma * sigma - n * wlf * wlf - 4.0 * n * wlf - 3.0 * n) / (-4.0 * wlf - 4.0);
    let m = m_ideal.round() as i64;
    let mut out = [0usize; 3];
    for (i, o) in out.iter_mut().enumerate() {
        *o = if (i as i64) < m {
            wl as usize
        } else {
            wu as usize
        };
    }
    out
}

fn box_h(src: &[u8], dst: &mut [u8], w: usize, r: usize) {
    let n = (2 * r + 1) as u32;
    let half = n / 2;
    src.par_chunks(w * 4)
        .zip(dst.par_chunks_mut(w * 4))
        .for_each(|(row, out)| {
            let mut acc = [0u32; 4];
            for x in 0..=r.min(w - 1) {
                for c in 0..4 {
                    acc[c] += row[x * 4 + c] as u32;
                }
            }
            for x in 0..w {
                for c in 0..4 {
                    out[x * 4 + c] = ((acc[c] + half) / n).min(255) as u8;
                }
                let add = x + r + 1;
                if add < w {
                    for c in 0..4 {
                        acc[c] += row[add * 4 + c] as u32;
                    }
                }
                if x >= r {
                    let sub = x - r;
                    for c in 0..4 {
                        acc[c] -= row[sub * 4 + c] as u32;
                    }
                }
            }
        });
}

fn box_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let n = (2 * r + 1) as u32;
    let half = n / 2;
    let stride = w * 4;
    // Process vertical strips in parallel, each with its own running sums.
    let strip = 64usize;
    let strips: Vec<usize> = (0..w).step_by(strip).collect();
    let dst_ptr = SendPtr(dst.as_mut_ptr());
    strips.par_iter().for_each(|&x0| {
        let x1 = (x0 + strip).min(w);
        let cols = (x1 - x0) * 4;
        let mut acc = vec![0u32; cols];
        for y in 0..=r.min(h - 1) {
            let row = &src[y * stride + x0 * 4..y * stride + x1 * 4];
            for (a, v) in acc.iter_mut().zip(row) {
                *a += *v as u32;
            }
        }
        for y in 0..h {
            // SAFETY: strips cover disjoint column ranges, so writes never alias.
            let out = unsafe {
                std::slice::from_raw_parts_mut(dst_ptr.get().add(y * stride + x0 * 4), cols)
            };
            for (o, a) in out.iter_mut().zip(&acc) {
                *o = ((*a + half) / n).min(255) as u8;
            }
            let add = y + r + 1;
            if add < h {
                let row = &src[add * stride + x0 * 4..add * stride + x1 * 4];
                for (a, v) in acc.iter_mut().zip(row) {
                    *a += *v as u32;
                }
            }
            if y >= r {
                let sub = y - r;
                let row = &src[sub * stride + x0 * 4..sub * stride + x1 * 4];
                for (a, v) in acc.iter_mut().zip(row) {
                    *a -= *v as u32;
                }
            }
        }
    });
}

#[derive(Clone, Copy)]
struct SendPtr(*mut u8);
// SAFETY: only used to hand disjoint column ranges to worker threads in `box_v`.
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}
impl SendPtr {
    fn get(self) -> *mut u8 {
        self.0
    }
}

/// 2×2 box downsample (odd edges are averaged with themselves).
fn half(p: &sk::Pixmap) -> sk::Pixmap {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let src = p.data();
    let mut out = vec![0u8; nw * nh * 4];
    out.par_chunks_mut(nw * 4).enumerate().for_each(|(y, row)| {
        let y0 = (y * 2).min(h - 1);
        let y1 = (y * 2 + 1).min(h - 1);
        for x in 0..nw {
            let x0 = (x * 2).min(w - 1);
            let x1 = (x * 2 + 1).min(w - 1);
            for c in 0..4 {
                let s = src[(y0 * w + x0) * 4 + c] as u32
                    + src[(y0 * w + x1) * 4 + c] as u32
                    + src[(y1 * w + x0) * 4 + c] as u32
                    + src[(y1 * w + x1) * 4 + c] as u32;
                row[x * 4 + c] = ((s + 2) / 4) as u8;
            }
        }
    });
    sk::Pixmap::from_vec(
        out,
        sk::IntSize::from_wh(nw as u32, nh as u32).expect("non-zero"),
    )
    .expect("valid pixmap")
}

/// In-place gaussian blur (σ = `sigma` pixels) of a premultiplied pixmap.
///
/// Large radii are blurred at reduced resolution and scaled back up with bilinear
/// filtering - visually indistinguishable, and up to 16× less work.
pub fn gaussian_blur(p: &mut sk::Pixmap, sigma: f64) {
    if sigma < 0.3 || p.width() == 0 || p.height() == 0 {
        return;
    }
    let mut levels = 0;
    let mut s = sigma;
    while s >= 6.0
        && levels < 3
        && (p.width() >> (levels + 1)) >= 8
        && (p.height() >> (levels + 1)) >= 8
    {
        s /= 2.0;
        levels += 1;
    }
    if levels == 0 {
        box_blur3(p, sigma);
        return;
    }
    let mut small = half(p);
    for _ in 1..levels {
        small = half(&small);
    }
    box_blur3(&mut small, s);
    upsample_into(&small, p);
}

/// Fixed-point bilinear resize of `src` into the full extent of `dst` (premultiplied safe).
fn upsample_into(src: &sk::Pixmap, dst: &mut sk::Pixmap) {
    let (sw, sh) = (src.width() as usize, src.height() as usize);
    let (dw, dh) = (dst.width() as usize, dst.height() as usize);
    let fx = sw as f32 / dw as f32;
    let fy = sh as f32 / dh as f32;
    let axis = |i: usize, f: f32, n: usize| -> (usize, usize, u32) {
        let s = ((i as f32 + 0.5) * f - 0.5).max(0.0);
        let i0 = (s.floor() as usize).min(n - 1);
        let i1 = (i0 + 1).min(n - 1);
        let w = (((s - i0 as f32) * 256.0) as u32).min(256);
        (i0, i1, w)
    };
    let xs: Vec<(usize, usize, u32)> = (0..dw).map(|x| axis(x, fx, sw)).collect();
    let s = src.data();
    dst.data_mut()
        .par_chunks_mut(dw * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let (y0, y1, wy) = axis(y, fy, sh);
            let r0 = &s[y0 * sw * 4..(y0 + 1) * sw * 4];
            let r1 = &s[y1 * sw * 4..(y1 + 1) * sw * 4];
            for (x, &(x0, x1, wx)) in xs.iter().enumerate() {
                for c in 0..4 {
                    let a = r0[x0 * 4 + c] as u32 * (256 - wx) + r0[x1 * 4 + c] as u32 * wx;
                    let b = r1[x0 * 4 + c] as u32 * (256 - wx) + r1[x1 * 4 + c] as u32 * wx;
                    row[x * 4 + c] = ((a * (256 - wy) + b * wy + 32768) >> 16) as u8;
                }
            }
        });
}

/// Full-resolution three-pass box blur.
fn box_blur3(p: &mut sk::Pixmap, sigma: f64) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let mut tmp = vec![0u8; w * h * 4];
    for size in boxes_for_gauss(sigma) {
        let r = (size - 1) / 2;
        if r == 0 {
            continue;
        }
        box_h(p.data(), &mut tmp, w, r);
        box_v(&tmp, p.data_mut(), w, h, r);
    }
}

/// A solid-colored, blurred silhouette of `layer`.
fn silhouette(layer: &sk::Pixmap, color: Color, sigma: f64, strength: f64) -> sk::Pixmap {
    let mut s = layer.clone();
    let [r, g, b, a] = [
        color.r as f64,
        color.g as f64,
        color.b as f64,
        color.a as f64,
    ];
    s.data_mut()
        .par_chunks_mut(4 * 1024)
        .flat_map_iter(|c| c.chunks_exact_mut(4))
        .for_each(|px| {
            let alpha = px[3] as f64 / 255.0 * a;
            px[0] = (r * alpha * 255.0 + 0.5) as u8;
            px[1] = (g * alpha * 255.0 + 0.5) as u8;
            px[2] = (b * alpha * 255.0 + 0.5) as u8;
            px[3] = (alpha * 255.0 + 0.5) as u8;
        });
    gaussian_blur(&mut s, sigma);
    if (strength - 1.0).abs() > 1e-3 {
        let k = strength.max(0.0);
        s.data_mut().par_chunks_mut(4).for_each(|px| {
            let a = (px[3] as f64 * k).min(255.0);
            let f = if px[3] > 0 { a / px[3] as f64 } else { 0.0 };
            for c in &mut px[..3] {
                *c = (*c as f64 * f).min(a) as u8;
            }
            px[3] = a as u8;
        });
    }
    s
}

/// Integer source-over composite of premultiplied `src` onto `dst` at `(dx, dy)`.
pub fn composite_over(dst: &mut sk::Pixmap, src: &sk::Pixmap, dx: i32, dy: i32, opacity: f32) {
    let (dw, dh) = (dst.width() as i64, dst.height() as i64);
    let (sw, sh) = (src.width() as i64, src.height() as i64);
    let x0 = (dx as i64).max(0);
    let y0 = (dy as i64).max(0);
    let x1 = (dx as i64 + sw).min(dw);
    let y1 = (dy as i64 + sh).min(dh);
    if x1 <= x0 || y1 <= y0 || opacity <= 0.0 {
        return;
    }
    let o = (opacity.clamp(0.0, 1.0) * 256.0).round() as u32;
    let s = src.data();
    let (dwu, swu) = (dw as usize, sw as usize);
    let span = (x1 - x0) as usize;
    let rows = &mut dst.data_mut()[y0 as usize * dwu * 4..y1 as usize * dwu * 4];
    rows.par_chunks_mut(dwu * 4)
        .enumerate()
        .for_each(|(ry, row)| {
            let sy = (y0 + ry as i64 - dy as i64) as usize;
            let sx0 = (x0 - dx as i64) as usize;
            let srow = &s[(sy * swu + sx0) * 4..(sy * swu + sx0 + span) * 4];
            let drow = &mut row[x0 as usize * 4..(x0 as usize + span) * 4];
            for (d, sp) in drow.chunks_exact_mut(4).zip(srow.chunks_exact(4)) {
                let mut a = sp[3] as u32;
                if a == 0 {
                    continue;
                }
                let (mut r, mut g, mut b) = (sp[0] as u32, sp[1] as u32, sp[2] as u32);
                if o < 256 {
                    r = (r * o) >> 8;
                    g = (g * o) >> 8;
                    b = (b * o) >> 8;
                    a = (a * o) >> 8;
                }
                if a >= 255 {
                    d[0] = r as u8;
                    d[1] = g as u8;
                    d[2] = b as u8;
                    d[3] = 255;
                    continue;
                }
                let inv = 255 - a;
                d[0] = (r + (d[0] as u32 * inv + 127) / 255).min(255) as u8;
                d[1] = (g + (d[1] as u32 * inv + 127) / 255).min(255) as u8;
                d[2] = (b + (d[2] as u32 * inv + 127) / 255).min(255) as u8;
                d[3] = (a + (d[3] as u32 * inv + 127) / 255).min(255) as u8;
            }
        });
}

/// Composite a drop shadow under `layer`.
pub fn drop_shadow(layer: &mut sk::Pixmap, color: Color, dx: f64, dy: f64, sigma: f64) {
    let shadow = silhouette(layer, color, sigma, 1.0);
    let mut out = sk::Pixmap::new(layer.width(), layer.height()).expect("non-empty layer");
    composite_over(&mut out, &shadow, dx.round() as i32, dy.round() as i32, 1.0);
    composite_over(&mut out, layer, 0, 0, 1.0);
    *layer = out;
}

/// Composite a soft glow under `layer`.
pub fn glow(layer: &mut sk::Pixmap, color: Color, sigma: f64, strength: f64) {
    let mut out = silhouette(layer, color, sigma, strength);
    composite_over(&mut out, layer, 0, 0, 1.0);
    *layer = out;
}

/// Apply brightness / contrast / saturation / hue / invert.
pub fn color_adjust(p: &mut sk::Pixmap, adj: &ColorAdjust) {
    if adj.is_identity() {
        return;
    }
    let (s, c) = adj.hue.to_radians().sin_cos();
    let hue = [
        [
            0.213 + c * 0.787 - s * 0.213,
            0.715 - c * 0.715 - s * 0.715,
            0.072 - c * 0.072 + s * 0.928,
        ],
        [
            0.213 - c * 0.213 + s * 0.143,
            0.715 + c * 0.285 + s * 0.140,
            0.072 - c * 0.072 - s * 0.283,
        ],
        [
            0.213 - c * 0.213 - s * 0.787,
            0.715 - c * 0.715 + s * 0.715,
            0.072 + c * 0.928 + s * 0.072,
        ],
    ];
    let a = *adj;
    p.data_mut().par_chunks_mut(4).for_each(|px| {
        let alpha = px[3] as f64 / 255.0;
        if alpha <= 0.0 {
            return;
        }
        let mut rgb = [
            px[0] as f64 / 255.0 / alpha,
            px[1] as f64 / 255.0 / alpha,
            px[2] as f64 / 255.0 / alpha,
        ];
        if a.hue != 0.0 {
            let o = rgb;
            for (i, row) in hue.iter().enumerate() {
                rgb[i] = row[0] * o[0] + row[1] * o[1] + row[2] * o[2];
            }
        }
        for v in &mut rgb {
            *v *= a.brightness;
            *v = (*v - 0.5) * a.contrast + 0.5;
        }
        if a.saturation != 1.0 {
            let l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            for v in &mut rgb {
                *v = l + (*v - l) * a.saturation;
            }
        }
        if a.invert != 0.0 {
            let k = a.invert.clamp(0.0, 1.0);
            for v in &mut rgb {
                *v += (1.0 - 2.0 * *v) * k;
            }
        }
        for i in 0..3 {
            px[i] = (rgb[i].clamp(0.0, 1.0) * alpha * 255.0 + 0.5) as u8;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_preserves_mass_roughly() {
        let mut p = sk::Pixmap::new(64, 64).unwrap();
        let mut paint = sk::Paint::default();
        paint.set_color_rgba8(255, 255, 255, 255);
        p.fill_rect(
            sk::Rect::from_xywh(24.0, 24.0, 16.0, 16.0).unwrap(),
            &paint,
            sk::Transform::identity(),
            None,
        );
        let before: u64 = p.data().iter().skip(3).step_by(4).map(|&a| a as u64).sum();
        gaussian_blur(&mut p, 4.0);
        let after: u64 = p.data().iter().skip(3).step_by(4).map(|&a| a as u64).sum();
        let ratio = after as f64 / before as f64;
        assert!((0.9..1.1).contains(&ratio), "ratio {ratio}");
        // Spread: a pixel outside the original square is now non-zero.
        assert!(p.pixel(20, 32).unwrap().alpha() > 0);
    }

    #[test]
    fn adjust_identity_is_noop() {
        let mut p = sk::Pixmap::new(4, 4).unwrap();
        p.fill(sk::Color::from_rgba8(10, 20, 30, 255));
        let before = p.data().to_vec();
        color_adjust(&mut p, &ColorAdjust::default());
        assert_eq!(before, p.data());
    }
}
