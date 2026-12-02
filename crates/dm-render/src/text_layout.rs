//! Text shaping (rustybuzz) and line layout.

use crate::fonts::{FaceData, FontSystem};
use dm_scene::{GlyphInfo, TextAlign, TextStyle};
use std::sync::Arc;

/// A shaped glyph positioned in the text box (origin top-left, y down, `y` = baseline).
#[derive(Clone)]
pub struct PositionedGlyph {
    pub face: Arc<FaceData>,
    pub glyph: u16,
    pub x: f64,
    pub y: f64,
    /// Pixels per font unit.
    pub scale: f64,
    pub advance: f64,
    pub info: GlyphInfo,
}

/// The result of laying out a text block.
#[derive(Clone, Default)]
pub struct TextLayout {
    pub glyphs: Vec<PositionedGlyph>,
    pub width: f64,
    pub height: f64,
    pub lines: usize,
}

struct Shaped {
    face: Arc<FaceData>,
    glyph: u16,
    advance: f64,
    x_off: f64,
    y_off: f64,
    ch: char,
}

/// Shape and lay out `text`.
pub fn layout(fonts: &FontSystem, text: &str, style: &TextStyle) -> TextLayout {
    let Some(primary_id) = fonts.resolve(&style.families, style.weight, style.italic) else {
        return TextLayout::default();
    };
    let Some(primary) = fonts.face(primary_id) else {
        return TextLayout::default();
    };
    let size = style.size.max(0.0);
    let line_h = size * style.line_height.max(0.0);
    let pscale = size / primary.units_per_em.max(1.0);
    let ascent = primary.ascender * pscale;
    let descent = primary.descender * pscale; // negative
    let baseline_in_line = (line_h - (ascent - descent)) / 2.0 + ascent;

    let mut lines: Vec<Vec<Shaped>> = Vec::new();
    for paragraph in text.split('\n') {
        let shaped = shape_paragraph(fonts, paragraph, style, &primary, size);
        match style.max_width {
            Some(maxw) if maxw > 0.0 => lines.extend(wrap(shaped, maxw)),
            _ => lines.push(shaped),
        }
    }

    let line_width = |l: &[Shaped]| -> f64 {
        let trimmed = l
            .iter()
            .rposition(|g| !g.ch.is_whitespace())
            .map(|i| i + 1)
            .unwrap_or(0);
        if trimmed == 0 {
            return 0.0;
        }
        // Tracking is added after every glyph; the last one should not count.
        l[..trimmed].iter().map(|g| g.advance).sum::<f64>() - style.letter_spacing
    };
    let widths: Vec<f64> = lines.iter().map(|l| line_width(l)).collect();
    let content_w = widths.iter().cloned().fold(0.0, f64::max);
    let box_w = style.max_width.unwrap_or(content_w).max(content_w);
    let count: usize = lines.iter().map(|l| l.len()).sum();

    let mut out = Vec::with_capacity(count);
    let mut index = 0;
    let mut word = 0;
    for (li, (line, w)) in lines.into_iter().zip(widths).enumerate() {
        let mut x = match style.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (box_w - w) / 2.0,
            TextAlign::Right => box_w - w,
        };
        let y = li as f64 * line_h + baseline_in_line;
        // A line break separates words just like a space does.
        let mut prev_space = true;
        for g in line {
            let space = g.ch.is_whitespace();
            if !space && prev_space && index > 0 {
                word += 1;
            }
            prev_space = space;
            let scale = size / g.face.units_per_em.max(1.0);
            out.push(PositionedGlyph {
                glyph: g.glyph,
                x: x + g.x_off,
                y: y - g.y_off,
                scale,
                advance: g.advance,
                info: GlyphInfo {
                    index,
                    count,
                    line: li,
                    word,
                    ch: g.ch,
                },
                face: g.face,
            });
            x += g.advance;
            index += 1;
        }
    }
    let n_lines = text.split('\n').count().max(1);
    let lines_count = out.iter().map(|g| g.info.line + 1).max().unwrap_or(n_lines);
    TextLayout {
        glyphs: out,
        width: box_w,
        height: lines_count.max(1) as f64 * line_h,
        lines: lines_count,
    }
}

fn shape_paragraph(
    fonts: &FontSystem,
    paragraph: &str,
    style: &TextStyle,
    primary: &Arc<FaceData>,
    size: f64,
) -> Vec<Shaped> {
    // Itemise into runs that share a font.
    let mut runs: Vec<(usize, usize, Arc<FaceData>)> = Vec::new();
    for (i, ch) in paragraph.char_indices() {
        let face = if ch.is_whitespace() || ch.is_control() || primary.has_glyph(ch) {
            primary.clone()
        } else {
            fonts
                .fallback_for(ch, style.weight, style.italic)
                .and_then(|id| fonts.face(id))
                .unwrap_or_else(|| primary.clone())
        };
        let end = i + ch.len_utf8();
        match runs.last_mut() {
            Some((_, e, f)) if Arc::ptr_eq(f, &face) => *e = end,
            _ => runs.push((i, end, face)),
        }
    }

    let mut out = Vec::new();
    for (start, end, face_data) in runs {
        let Some(face) = face_data.face() else {
            continue;
        };
        let run = &paragraph[start..end];
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(run);
        buf.guess_segment_properties();
        let shaped = rustybuzz::shape(&face, &[], buf);
        let scale = size / face_data.units_per_em.max(1.0);
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let ch = run[info.cluster as usize..].chars().next().unwrap_or(' ');
            out.push(Shaped {
                face: face_data.clone(),
                glyph: info.glyph_id as u16,
                advance: pos.x_advance as f64 * scale + style.letter_spacing,
                x_off: pos.x_offset as f64 * scale,
                y_off: pos.y_offset as f64 * scale,
                ch,
            });
        }
    }
    out
}

/// Greedy line breaking at whitespace; words longer than the line are broken anywhere.
fn wrap(glyphs: Vec<Shaped>, max_w: f64) -> Vec<Vec<Shaped>> {
    let mut lines: Vec<Vec<Shaped>> = Vec::new();
    let mut line: Vec<Shaped> = Vec::new();
    let mut width = 0.0;
    let mut last_break: Option<usize> = None;
    for g in glyphs {
        let is_space = g.ch.is_whitespace();
        if !is_space && width + g.advance > max_w && !line.is_empty() {
            if let Some(b) = last_break.filter(|&b| b > 0 && b < line.len() + 1) {
                let rest = line.split_off(b);
                lines.push(std::mem::take(&mut line));
                line = rest;
            } else {
                lines.push(std::mem::take(&mut line));
            }
            width = line.iter().map(|g| g.advance).sum();
            last_break = None;
        }
        width += g.advance;
        line.push(g);
        if is_space {
            last_break = Some(line.len());
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    // Drop leading spaces of wrapped lines.
    for l in lines.iter_mut().skip(1) {
        let lead = l.iter().take_while(|g| g.ch.is_whitespace()).count();
        l.drain(..lead);
    }
    lines
}
