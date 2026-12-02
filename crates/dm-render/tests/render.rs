use dm_render::{MotionBlur, RenderOptions, Renderer};
use dm_scene::prelude::*;
use std::sync::OnceLock;

fn renderer() -> &'static Renderer {
    static R: OnceLock<Renderer> = OnceLock::new();
    R.get_or_init(|| Renderer::new(RenderOptions::default()))
}

fn px(p: &dm_render::Pixmap, x: u32, y: u32) -> [u8; 4] {
    let c = p.pixel(x, y).unwrap().demultiply();
    [c.red(), c.green(), c.blue(), c.alpha()]
}

fn render(node: Node, w: u32, h: u32) -> dm_render::Pixmap {
    renderer().render_node(&node, w, h, Color::BLACK, 30.0)
}

#[test]
fn rect_is_centered_on_position() {
    let p = render(
        rect(20.0, 20.0).fill(Color::rgb(255, 0, 0)).at(50.0, 50.0),
        100,
        100,
    );
    assert_eq!(px(&p, 50, 50), [255, 0, 0, 255]);
    assert_eq!(px(&p, 45, 45), [255, 0, 0, 255]);
    assert_eq!(px(&p, 35, 50), [0, 0, 0, 255]);
}

#[test]
fn rotation_is_degrees() {
    // A 60x10 bar rotated 90° becomes 10x60.
    let p = render(
        rect(60.0, 10.0)
            .fill(Color::WHITE)
            .at(50.0, 50.0)
            .rotate(90.0),
        100,
        100,
    );
    assert_eq!(px(&p, 50, 25)[0], 255);
    assert_eq!(px(&p, 25, 50)[0], 0);
}

#[test]
fn anchor_top_left() {
    let p = render(
        rect(20.0, 20.0)
            .fill(Color::WHITE)
            .anchor(0.0, 0.0)
            .at(10.0, 10.0),
        100,
        100,
    );
    assert_eq!(px(&p, 12, 12)[0], 255);
    assert_eq!(px(&p, 8, 8)[0], 0);
    assert_eq!(px(&p, 28, 28)[0], 255);
}

#[test]
fn group_opacity_composites_once() {
    // Two overlapping opaque rects in a 50% group must look like one 50% rect.
    let g = group([
        rect(40.0, 40.0).fill(Color::WHITE).at(40.0, 50.0),
        rect(40.0, 40.0).fill(Color::WHITE).at(60.0, 50.0),
    ])
    .opacity(0.5);
    let p = render(g, 100, 100);
    let a = px(&p, 50, 50)[0];
    let b = px(&p, 30, 50)[0];
    assert!((a as i32 - b as i32).abs() <= 1, "{a} vs {b}");
    assert!((120..=135).contains(&a), "{a}");
}

#[test]
fn mask_hides_outside() {
    let n = rect(100.0, 100.0)
        .fill(Color::WHITE)
        .at(50.0, 50.0)
        .mask(rect(20.0, 20.0).at(50.0, 50.0));
    let p = render(n, 100, 100);
    assert_eq!(px(&p, 50, 50)[0], 255);
    assert_eq!(px(&p, 10, 10)[0], 0);
}

#[test]
fn inverted_mask() {
    let n = rect(100.0, 100.0)
        .fill(Color::WHITE)
        .at(50.0, 50.0)
        .mask_inverted(rect(20.0, 20.0).at(50.0, 50.0));
    let p = render(n, 100, 100);
    assert_eq!(px(&p, 50, 50)[0], 0);
    assert_eq!(px(&p, 10, 10)[0], 255);
}

#[test]
fn blur_spreads() {
    let n = rect(20.0, 20.0).fill(Color::WHITE).at(50.0, 50.0).blur(6.0);
    let p = render(n, 100, 100);
    let edge = px(&p, 36, 50)[0];
    assert!(edge > 5 && edge < 250, "{edge}");
}

#[test]
fn gradient_goes_left_to_right() {
    let n = rect(100.0, 10.0)
        .fill(Paint::linear(90.0, [Color::BLACK, Color::WHITE]))
        .at(50.0, 5.0);
    let p = render(n, 100, 10);
    assert!(px(&p, 5, 5)[0] < px(&p, 50, 5)[0]);
    assert!(px(&p, 50, 5)[0] < px(&p, 95, 5)[0]);
}

#[test]
fn trim_draws_part() {
    let n = line(0.0, 50.0, 100.0, 50.0)
        .stroke(Color::WHITE, 10.0)
        .line_cap(LineCap::Butt)
        .trim(0.0, 0.5);
    let p = render(n, 100, 100);
    assert_eq!(px(&p, 25, 50)[0], 255);
    assert_eq!(px(&p, 75, 50)[0], 0);
}

#[test]
fn text_renders_glyphs() {
    if renderer().fonts().is_empty() {
        eprintln!("no system fonts; skipping");
        return;
    }
    let n = text("HELLO")
        .font_size(40.0)
        .fill(Color::WHITE)
        .at(100.0, 25.0);
    let p = render(n, 200, 50);
    let lit = p.data().chunks(4).filter(|c| c[0] > 128).count();
    assert!(lit > 200, "only {lit} lit pixels");
    // Text is centred: nothing in the far corners.
    assert_eq!(px(&p, 1, 1)[0], 0);
}

#[test]
fn text_reveal_hides_glyphs() {
    if renderer().fonts().is_empty() {
        return;
    }
    let full = render(text("WWWW").font_size(40.0).at(100.0, 25.0), 200, 50);
    let half = render(
        text("WWWW").font_size(40.0).at(100.0, 25.0).reveal(2.0),
        200,
        50,
    );
    let count = |p: &dm_render::Pixmap| p.data().chunks(4).filter(|c| c[0] > 128).count();
    let (f, h) = (count(&full), count(&half));
    assert!(h < f * 7 / 10 && h > f * 3 / 10, "full {f} half {h}");
}

#[test]
fn scale_option_scales_output() {
    let r = Renderer::with_fonts(
        RenderOptions {
            scale: 2.0,
            ..Default::default()
        },
        renderer().fonts().clone(),
    );
    let comp = Composition::new("t", 50, 50, 30.0, 1, |_| {
        rect(10.0, 10.0).fill(Color::WHITE).at(25.0, 25.0)
    })
    .resolve(None)
    .unwrap();
    let p = r.render(&comp, 0.0);
    assert_eq!((p.width(), p.height()), (100, 100));
    assert_eq!(px(&p, 50, 50)[0], 255);
    assert_eq!(px(&p, 38, 50)[0], 0);
}

#[test]
fn motion_blur_smears_moving_object() {
    let comp = Composition::new("mb", 100, 20, 30.0, 10, |ctx| {
        rect(4.0, 20.0)
            .fill(Color::WHITE)
            .at(10.0 + ctx.frame * 20.0, 10.0)
    })
    .resolve(None)
    .unwrap();
    let r = Renderer::with_fonts(
        RenderOptions {
            motion_blur: Some(MotionBlur {
                samples: 16,
                shutter_angle: 360.0,
            }),
            ..Default::default()
        },
        renderer().fonts().clone(),
    );
    let p = r.render(&comp, 2.0);
    // Object centre at x=50, moves 20px/frame: smeared over ~40..60 with partial intensity.
    let v = px(&p, 43, 10)[0];
    assert!(v > 10 && v < 200, "{v}");
}

#[test]
fn transparent_background() {
    let p = renderer().render_node(&empty(), 10, 10, Color::TRANSPARENT, 30.0);
    assert_eq!(px(&p, 5, 5)[3], 0);
}
