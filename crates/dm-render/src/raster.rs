//! Scene tree rasterization.

use crate::{Renderer, convert, effects};
use dm_core::{Color, Vec2};
use dm_scene::{
    Anchor, BlendMode, Content, Effect, Fit, GlyphStyle, HtmlNode, ImageNode, MaskMode, Node,
    ShapeNode, TextNode, Trim, VideoNode,
};
use kurbo::{BezPath, ParamCurve, ParamCurveArclen, PathSeg, Shape};
use tiny_skia as sk;

/// Per-frame drawing context.
pub(crate) struct DrawCtx {
    pub fps: f64,
    /// Canvas size; caps decoded video resolution.
    pub max_w: u32,
    pub max_h: u32,
}

const UNBOUNDED: kurbo::Rect = kurbo::Rect {
    x0: -1e7,
    y0: -1e7,
    x1: 1e7,
    y1: 1e7,
};

const ARCLEN_ACCURACY: f64 = 0.01;

impl Renderer {
    pub(crate) fn draw_node(
        &self,
        dc: &DrawCtx,
        node: &Node,
        target: &mut sk::Pixmap,
        parent: sk::Transform,
        opacity: f32,
    ) {
        let opacity = opacity * node.opacity as f32;
        if opacity <= 1.0 / 512.0 || node.is_empty() {
            return;
        }
        let local = self.local_transform(dc, node);
        let ts = parent.pre_concat(local);
        if !ts.is_finite() || convert::scale_of(ts) < 1e-6 {
            return;
        }
        let is_group = matches!(&node.content, Content::Group(_));
        let multi_child = matches!(&node.content, Content::Group(c) if c.len() > 1);
        // Leaves apply blend modes directly while rasterizing; only groups, effects and
        // masks need an offscreen layer.
        let needs_layer = !node.effects.is_empty()
            || node.mask.is_some()
            || (is_group && node.blend != BlendMode::Normal)
            || (multi_child && opacity < 0.999);
        if needs_layer {
            self.draw_layered(dc, node, target, parent, ts, opacity);
        } else {
            self.draw_content(dc, node, target, ts, opacity, convert::blend(node.blend));
        }
    }

    fn draw_layered(
        &self,
        dc: &DrawCtx,
        node: &Node,
        target: &mut sk::Pixmap,
        parent: sk::Transform,
        ts: sk::Transform,
        opacity: f32,
    ) {
        let s = convert::scale_of(ts);
        let pad: f64 = node.effects.iter().map(|e| e.padding()).sum::<f64>() * s;
        let full = kurbo::Rect::new(0.0, 0.0, target.width() as f64, target.height() as f64);
        let Some(content) = self.content_device_bounds(dc, node, ts) else {
            return;
        };
        let mut region = content.inflate(pad + 2.0, pad + 2.0);
        if let Some(m) = &node.mask {
            if !m.mode.is_inverted() {
                match self.node_device_bounds(dc, &m.node, parent) {
                    Some(mb) => region = region.intersect(mb.inflate(2.0, 2.0)),
                    None => return,
                }
            }
        }
        region = region.intersect(full.inflate(pad, pad));
        let (x0, y0, x1, y1) = (
            region.x0.floor(),
            region.y0.floor(),
            region.x1.ceil(),
            region.y1.ceil(),
        );
        if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
            return;
        }
        let (w, h) = ((x1 - x0) as u32, (y1 - y0) as u32);
        let Some(mut layer) = sk::Pixmap::new(w, h) else {
            return;
        };
        let shift = |t: sk::Transform| t.post_translate(-x0 as f32, -y0 as f32);
        self.draw_content(
            dc,
            node,
            &mut layer,
            shift(ts),
            1.0,
            sk::BlendMode::SourceOver,
        );

        for e in &node.effects {
            match e {
                Effect::Blur(r) => effects::gaussian_blur(&mut layer, r * s),
                Effect::DropShadow {
                    color,
                    offset,
                    blur,
                } => effects::drop_shadow(&mut layer, *color, offset.x * s, offset.y * s, blur * s),
                Effect::Glow {
                    color,
                    radius,
                    strength,
                } => effects::glow(&mut layer, *color, radius * s, *strength),
                Effect::Adjust(a) => effects::color_adjust(&mut layer, a),
            }
        }

        if let Some(m) = &node.mask {
            let Some(mut ml) = sk::Pixmap::new(w, h) else {
                return;
            };
            self.draw_node(dc, &m.node, &mut ml, shift(parent), 1.0);
            let kind = match m.mode {
                MaskMode::Alpha | MaskMode::InvertedAlpha => sk::MaskType::Alpha,
                MaskMode::Luminance | MaskMode::InvertedLuminance => sk::MaskType::Luminance,
            };
            let mut mask = sk::Mask::from_pixmap(ml.as_ref(), kind);
            if m.mode.is_inverted() {
                mask.invert();
            }
            layer.apply_mask(&mask);
        }

        if node.blend == BlendMode::Normal {
            effects::composite_over(target, &layer, x0 as i32, y0 as i32, opacity);
        } else {
            target.draw_pixmap(
                x0 as i32,
                y0 as i32,
                layer.as_ref(),
                &sk::PixmapPaint {
                    opacity,
                    blend_mode: convert::blend(node.blend),
                    quality: sk::FilterQuality::Nearest,
                },
                sk::Transform::identity(),
                None,
            );
        }
    }

    fn draw_content(
        &self,
        dc: &DrawCtx,
        node: &Node,
        target: &mut sk::Pixmap,
        ts: sk::Transform,
        opacity: f32,
        blend: sk::BlendMode,
    ) {
        match &node.content {
            Content::Empty => {}
            Content::Group(children) => {
                for c in children {
                    self.draw_node(dc, c, target, ts, opacity);
                }
            }
            Content::Shape(s) => draw_shape(s, target, ts, opacity as f64, blend),
            Content::Text(t) => self.draw_text(t, target, ts, opacity as f64, blend),
            Content::Image(i) => self.draw_image(i, target, ts, opacity, blend),
            Content::Video(v) => self.draw_video(dc, v, target, ts, opacity, blend),
            Content::Audio(_) => {}
            Content::Html(h) => self.draw_html(h, target, ts, opacity, blend),
        }
    }

    // ------------------------------------------------------------------ transforms & bounds

    fn local_transform(&self, dc: &DrawCtx, node: &Node) -> sk::Transform {
        let t = &node.transform;
        let pivot = match t.anchor {
            Anchor::Origin => Vec2::ZERO,
            Anchor::Absolute(p) => p,
            Anchor::Relative(a) => match self.content_local_bounds(dc, node) {
                Some(b) => Vec2::new(b.x0 + a.x * b.width(), b.y0 + a.y * b.height()),
                None => Vec2::ZERO,
            },
        };
        let mut m = sk::Transform::from_translate(t.position.x as f32, t.position.y as f32);
        if t.rotation != 0.0 {
            m = m.pre_rotate(t.rotation as f32);
        }
        if t.skew != Vec2::ZERO {
            m = m.pre_concat(sk::Transform::from_skew(
                t.skew.x.to_radians().tan() as f32,
                t.skew.y.to_radians().tan() as f32,
            ));
        }
        if t.scale != Vec2::ONE {
            m = m.pre_scale(t.scale.x as f32, t.scale.y as f32);
        }
        if pivot != Vec2::ZERO {
            m = m.pre_translate(-pivot.x as f32, -pivot.y as f32);
        }
        m
    }

    /// Bounds of a node's content in its own local space.
    fn content_local_bounds(&self, dc: &DrawCtx, node: &Node) -> Option<kurbo::Rect> {
        match &node.content {
            Content::Empty => None,
            Content::Group(children) => union(
                children
                    .iter()
                    .filter_map(|c| self.node_device_bounds(dc, c, sk::Transform::identity())),
            ),
            Content::Shape(s) => Some(s.geometry.to_path().bounding_box()),
            Content::Text(t) => {
                let l = self.layout_text(&t.text, &t.style);
                Some(kurbo::Rect::new(0.0, 0.0, l.width, l.height))
            }
            Content::Image(i) => self
                .image_box(i)
                .map(|b| kurbo::Rect::new(0.0, 0.0, b.x, b.y)),
            Content::Video(v) => self
                .video_box(v)
                .map(|b| kurbo::Rect::new(0.0, 0.0, b.x, b.y)),
            Content::Audio(_) => None,
            Content::Html(h) => Some(kurbo::Rect::new(0.0, 0.0, h.width, h.height)),
        }
    }

    /// Device-space bounds of the content of `node`, drawn with full transform `ts`.
    fn content_device_bounds(
        &self,
        dc: &DrawCtx,
        node: &Node,
        ts: sk::Transform,
    ) -> Option<kurbo::Rect> {
        match &node.content {
            Content::Empty => None,
            Content::Group(children) => union(
                children
                    .iter()
                    .filter_map(|c| self.node_device_bounds(dc, c, ts)),
            ),
            Content::Shape(s) => {
                let b = s.geometry.to_path().bounding_box();
                let sw = s
                    .stroke
                    .as_ref()
                    .map(|st| st.width * st.miter_limit.max(1.0) / 2.0 + 1.0)
                    .unwrap_or(1.0);
                Some(convert::map_rect(ts, b.inflate(sw, sw)))
            }
            Content::Text(t) => {
                if t.glyph_fn.is_some() {
                    return Some(UNBOUNDED);
                }
                let l = self.layout_text(&t.text, &t.style);
                let pad = t.style.size * 0.5 + t.stroke.as_ref().map(|s| s.width).unwrap_or(0.0);
                Some(convert::map_rect(
                    ts,
                    kurbo::Rect::new(0.0, 0.0, l.width, l.height).inflate(pad, pad),
                ))
            }
            Content::Image(i) => self
                .image_box(i)
                .map(|b| convert::map_rect(ts, kurbo::Rect::new(0.0, 0.0, b.x, b.y))),
            Content::Video(v) => self
                .video_box(v)
                .map(|b| convert::map_rect(ts, kurbo::Rect::new(0.0, 0.0, b.x, b.y))),
            Content::Audio(_) => None,
            Content::Html(h) => Some(convert::map_rect(
                ts,
                kurbo::Rect::new(0.0, 0.0, h.width, h.height),
            )),
        }
    }

    /// Device-space bounds of a node (including its effects and mask) under `parent`.
    fn node_device_bounds(
        &self,
        dc: &DrawCtx,
        node: &Node,
        parent: sk::Transform,
    ) -> Option<kurbo::Rect> {
        if node.is_empty() || node.opacity <= 0.0 {
            return None;
        }
        let ts = parent.pre_concat(self.local_transform(dc, node));
        let mut b = self.content_device_bounds(dc, node, ts)?;
        let pad: f64 =
            node.effects.iter().map(|e| e.padding()).sum::<f64>() * convert::scale_of(ts);
        b = b.inflate(pad, pad);
        if let Some(m) = &node.mask {
            if !m.mode.is_inverted() {
                b = b.intersect(self.node_device_bounds(dc, &m.node, parent)?);
            }
        }
        Some(b)
    }

    // ------------------------------------------------------------------ text

    fn draw_text(
        &self,
        t: &TextNode,
        target: &mut sk::Pixmap,
        ts: sk::Transform,
        opacity: f64,
        blend: sk::BlendMode,
    ) {
        let layout = self.layout_text(&t.text, &t.style);
        if layout.glyphs.is_empty() {
            return;
        }
        let bounds = kurbo::Rect::new(0.0, 0.0, layout.width.max(1.0), layout.height.max(1.0));
        let size = t.style.size;
        let default_style = GlyphStyle::default();

        let mut batch = sk::PathBuilder::new();
        let mut batch_key: Option<(u16, Option<Color>)> = None;
        let flush = |batch: &mut sk::PathBuilder,
                     key: Option<(u16, Option<Color>)>,
                     target: &mut sk::Pixmap| {
            let b = std::mem::take(batch);
            let (Some((alpha_q, color)), Some(path)) = (key, b.finish()) else {
                return;
            };
            let alpha = alpha_q as f64 / 1000.0 * opacity;
            let fill = match color {
                Some(c) => Some(dm_scene::Paint::Solid(c)),
                None => t.fill.clone(),
            };
            if let Some(f) = fill {
                if crate::fastfill::fill_gradient(target, &path, &f, bounds, alpha, ts, blend) {
                    // Shaded by the fast gradient path.
                } else if let Some(sh) = convert::shader(&f, bounds, alpha) {
                    target.fill_path(
                        &path,
                        &convert::sk_paint(sh, blend),
                        sk::FillRule::Winding,
                        ts,
                        None,
                    );
                }
            }
            if let Some(st) = &t.stroke {
                if st.width > 0.0 {
                    if let Some(sh) = convert::shader(&st.paint, bounds, alpha) {
                        target.stroke_path(
                            &path,
                            &convert::sk_paint(sh, blend),
                            &convert::stroke(st),
                            ts,
                            None,
                        );
                    }
                }
            }
        };

        for g in &layout.glyphs {
            let mut alpha = 1.0f64;
            if let Some(r) = t.reveal {
                alpha *= (r - g.info.index as f64).clamp(0.0, 1.0);
            }
            let style = match &t.glyph_fn {
                Some(f) => (f.0)(&g.info),
                None => default_style,
            };
            alpha *= style.opacity.clamp(0.0, 1.0);
            if alpha <= 1e-3 {
                continue;
            }
            let Some(gp) = self.fonts.glyph_path(&g.face, g.glyph) else {
                continue;
            };
            let mut gt = sk::Transform::from_row(
                g.scale as f32,
                0.0,
                0.0,
                -g.scale as f32,
                g.x as f32,
                g.y as f32,
            );
            if style.offset != Vec2::ZERO || style.scale != 1.0 || style.rotation != 0.0 {
                let cx = g.x + g.advance / 2.0;
                let cy = g.y - size * 0.35;
                let m = sk::Transform::from_translate(
                    (cx + style.offset.x) as f32,
                    (cy + style.offset.y) as f32,
                )
                .pre_rotate(style.rotation as f32)
                .pre_scale(style.scale as f32, style.scale as f32)
                .pre_translate(-cx as f32, -cy as f32);
                gt = m.pre_concat(gt);
            }
            let Some(p) = (*gp).clone().transform(gt) else {
                continue;
            };
            let key = ((alpha * 1000.0).round() as u16, style.color);
            if batch_key != Some(key) {
                flush(&mut batch, batch_key, target);
                batch_key = Some(key);
            }
            batch.push_path(&p);
        }
        flush(&mut batch, batch_key, target);
    }

    // ------------------------------------------------------------------ media

    fn image_box(&self, i: &ImageNode) -> Option<Vec2> {
        let img = self.images.get(&i.source, |p| self.asset(p))?;
        let (w, h) = img.size();
        Some(i.size.resolve(Vec2::new(w as f64, h as f64)))
    }

    fn video_box(&self, v: &VideoNode) -> Option<Vec2> {
        let path = self.asset(&v.path)?;
        let info = self.videos.info(&path)?;
        Some(
            v.size
                .resolve(Vec2::new(info.width as f64, info.height as f64)),
        )
    }

    fn draw_image(
        &self,
        i: &ImageNode,
        target: &mut sk::Pixmap,
        ts: sk::Transform,
        opacity: f32,
        blend: sk::BlendMode,
    ) {
        let Some(img) = self.images.get(&i.source, |p| self.asset(p)) else {
            return;
        };
        let (iw, ih) = img.size();
        let bx = i.size.resolve(Vec2::new(iw as f64, ih as f64));
        let dest = fit_rect(iw as f64, ih as f64, bx, i.fit);
        let device_scale = convert::scale_of(ts) * dest.width() / iw.max(1) as f64;
        let level = img.level_for(device_scale);
        draw_raster(
            level,
            dest,
            bx,
            i.radius,
            target,
            ts,
            opacity,
            device_scale,
            blend,
        );
    }

    fn draw_video(
        &self,
        dc: &DrawCtx,
        v: &VideoNode,
        target: &mut sk::Pixmap,
        ts: sk::Transform,
        opacity: f32,
        blend: sk::BlendMode,
    ) {
        let Some(path) = self.asset(&v.path) else {
            return;
        };
        let Some((info, frame)) =
            self.videos
                .frame(&path, v.time.max(0.0), dc.fps, dc.max_w, dc.max_h)
        else {
            return;
        };
        let bx = v
            .size
            .resolve(Vec2::new(info.width as f64, info.height as f64));
        let dest = fit_rect(info.width as f64, info.height as f64, bx, v.fit);
        let device_scale = convert::scale_of(ts) * dest.width() / frame.width().max(1) as f64;
        draw_raster(
            &frame,
            dest,
            bx,
            v.radius,
            target,
            ts,
            opacity,
            device_scale,
            blend,
        );
    }
}

impl Renderer {
    #[cfg(feature = "html")]
    fn draw_html(
        &self,
        h: &HtmlNode,
        target: &mut sk::Pixmap,
        ts: sk::Transform,
        opacity: f32,
        blend: sk::BlendMode,
    ) {
        if h.width < 1.0 || h.height < 1.0 {
            return;
        }
        let root = self.options.asset_root.as_deref();
        let picture = match self.html.picture(h, self.options.scale, root) {
            Ok(p) => p,
            Err(e) => {
                self.fail(e);
                return;
            }
        };
        let bx = Vec2::new(h.width, h.height);
        let dest = kurbo::Rect::new(0.0, 0.0, h.width, h.height);
        let device_scale = convert::scale_of(ts) * h.width / picture.width().max(1) as f64;
        draw_raster(
            &picture,
            dest,
            bx,
            h.radius,
            target,
            ts,
            opacity,
            device_scale,
            blend,
        );
    }

    #[cfg(not(feature = "html"))]
    fn draw_html(
        &self,
        _h: &HtmlNode,
        _target: &mut sk::Pixmap,
        _ts: sk::Transform,
        _opacity: f32,
        _blend: sk::BlendMode,
    ) {
        self.fail("this build has no HTML layers (enable the `html` feature)".into());
    }
}

fn union(iter: impl Iterator<Item = kurbo::Rect>) -> Option<kurbo::Rect> {
    iter.reduce(|a, b| a.union(b))
}

fn fit_rect(iw: f64, ih: f64, bx: Vec2, fit: Fit) -> kurbo::Rect {
    let (iw, ih) = (iw.max(1.0), ih.max(1.0));
    let s = match fit {
        Fit::Fill => return kurbo::Rect::new(0.0, 0.0, bx.x, bx.y),
        Fit::Contain => (bx.x / iw).min(bx.y / ih),
        Fit::Cover => (bx.x / iw).max(bx.y / ih),
    };
    let (w, h) = (iw * s, ih * s);
    let (x, y) = ((bx.x - w) / 2.0, (bx.y - h) / 2.0);
    kurbo::Rect::new(x, y, x + w, y + h)
}

#[allow(clippy::too_many_arguments)]
fn draw_raster(
    pix: &sk::Pixmap,
    dest: kurbo::Rect,
    bx: Vec2,
    radius: f64,
    target: &mut sk::Pixmap,
    ts: sk::Transform,
    opacity: f32,
    device_scale: f64,
    blend: sk::BlendMode,
) {
    if bx.x <= 0.0 || bx.y <= 0.0 || dest.width() <= 0.0 || dest.height() <= 0.0 {
        return;
    }
    let clip = dest.intersect(kurbo::Rect::new(0.0, 0.0, bx.x, bx.y));
    let pattern_ts = sk::Transform::from_row(
        (dest.width() / pix.width() as f64) as f32,
        0.0,
        0.0,
        (dest.height() / pix.height() as f64) as f32,
        dest.x0 as f32,
        dest.y0 as f32,
    );
    let quality = if device_scale > 1.05 {
        sk::FilterQuality::Bicubic
    } else {
        sk::FilterQuality::Bilinear
    };
    let shader = sk::Pattern::new(
        pix.as_ref(),
        sk::SpreadMode::Pad,
        quality,
        opacity,
        pattern_ts,
    );
    let shape = if radius > 0.0 {
        clip.to_rounded_rect(radius.min(clip.width() / 2.0).min(clip.height() / 2.0))
            .to_path(0.05)
    } else {
        clip.to_path(0.05)
    };
    if let Some(path) = convert::path(&shape) {
        target.fill_path(
            &path,
            &convert::sk_paint(shader, blend),
            sk::FillRule::Winding,
            ts,
            None,
        );
    }
}

// ---------------------------------------------------------------------- shapes

fn draw_shape(
    s: &ShapeNode,
    target: &mut sk::Pixmap,
    ts: sk::Transform,
    opacity: f64,
    blend: sk::BlendMode,
) {
    let full = s.geometry.to_path();
    let bounds = full.bounding_box();
    let bez = if s.trim.is_full() {
        full
    } else {
        trim_path(&full, s.trim)
    };
    let Some(path) = convert::path(&bez) else {
        return;
    };
    if let Some(fill) = &s.fill {
        if crate::fastfill::fill_gradient(target, &path, fill, bounds, opacity, ts, blend) {
            // Shaded by the fast gradient path.
        } else if let Some(sh) = convert::shader(fill, bounds, opacity) {
            target.fill_path(
                &path,
                &convert::sk_paint(sh, blend),
                sk::FillRule::Winding,
                ts,
                None,
            );
        }
    }
    if let Some(st) = &s.stroke {
        if st.width > 0.0 {
            if let Some(sh) = convert::shader(&st.paint, bounds, opacity) {
                target.stroke_path(
                    &path,
                    &convert::sk_paint(sh, blend),
                    &convert::stroke(st),
                    ts,
                    None,
                );
            }
        }
    }
}

/// Keep only the `[start, end]` fraction (by arc length) of a path.
pub(crate) fn trim_path(p: &BezPath, trim: Trim) -> BezPath {
    let (mut s, mut e) = (trim.start.clamp(0.0, 1.0), trim.end.clamp(0.0, 1.0));
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    let mut out = BezPath::new();
    if e - s <= 1e-6 {
        return out;
    }
    let segs: Vec<PathSeg> = p.segments().collect();
    let lens: Vec<f64> = segs.iter().map(|sg| sg.arclen(ARCLEN_ACCURACY)).collect();
    let total: f64 = lens.iter().sum();
    if total <= 0.0 {
        return out;
    }
    let off = trim.offset.rem_euclid(1.0);
    let (a, b) = ((s + off) * total, (e + off) * total);
    if b <= total {
        extract(&segs, &lens, a, b, &mut out);
    } else if a >= total {
        extract(&segs, &lens, a - total, b - total, &mut out);
    } else {
        extract(&segs, &lens, a, total, &mut out);
        extract(&segs, &lens, 0.0, b - total, &mut out);
    }
    out
}

fn extract(segs: &[PathSeg], lens: &[f64], a: f64, b: f64, out: &mut BezPath) {
    let mut cum = 0.0;
    let mut last_end: Option<kurbo::Point> = None;
    for (seg, &len) in segs.iter().zip(lens) {
        let (s0, s1) = (cum, cum + len);
        cum = s1;
        if s1 <= a || s0 >= b || len <= 0.0 {
            continue;
        }
        let t0 = if a > s0 {
            seg.inv_arclen(a - s0, ARCLEN_ACCURACY)
        } else {
            0.0
        };
        let t1 = if b < s1 {
            seg.inv_arclen(b - s0, ARCLEN_ACCURACY)
        } else {
            1.0
        };
        let sub = seg.subsegment(t0..t1);
        let start = sub.start();
        if last_end.is_none_or(|p| p.distance(start) > 1e-6) {
            out.move_to(start);
        }
        match sub {
            PathSeg::Line(l) => out.line_to(l.p1),
            PathSeg::Quad(q) => out.quad_to(q.p1, q.p2),
            PathSeg::Cubic(c) => out.curve_to(c.p1, c.p2, c.p3),
        }
        last_end = Some(sub.end());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_half_line() {
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.line_to((100.0, 0.0));
        let t = trim_path(
            &p,
            Trim {
                start: 0.0,
                end: 0.5,
                offset: 0.0,
            },
        );
        let b = t.bounding_box();
        assert!((b.x1 - 50.0).abs() < 0.1, "{b:?}");
    }

    #[test]
    fn trim_wraps_with_offset() {
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.line_to((100.0, 0.0));
        let t = trim_path(
            &p,
            Trim {
                start: 0.0,
                end: 0.5,
                offset: 0.75,
            },
        );
        // Two pieces: [75, 100] and [0, 25].
        assert_eq!(t.segments().count(), 2);
    }
}
