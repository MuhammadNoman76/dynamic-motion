//! A 10 second, four scene product promo showing off the engine:
//! springs, per-glyph text animation, trim paths, procedural particles, cards with
//! shadows, an animated chart, a progress ring, blend modes and scene transitions.
//!
//! ```sh
//! cargo run --release --example showcase                                   # preview
//! cargo run --release --example showcase -- render -o out/showcase.mp4     # export
//! cargo run --release --example showcase -- render --motion-blur 8         # with motion blur
//! cargo run --release --example showcase -- still --frame 200              # one frame
//! ```

use dynamic_motion::prelude::*;

const W: f64 = 1920.0;
const H: f64 = 1080.0;

fn ink() -> Color {
    Color::hex("#e2e8f0")
}
fn muted() -> Color {
    Color::hex("#94a3b8")
}
fn cyan() -> Color {
    Color::hex("#22d3ee")
}
fn violet() -> Color {
    Color::hex("#a78bfa")
}
fn pink() -> Color {
    Color::hex("#f472b6")
}

/// Deep animated backdrop shared by every scene.
fn backdrop(ctx: &FrameCtx, hue_shift: f64) -> Node {
    let t = ctx.time();
    let blob = |seed: u64, color: Color, r: f64| {
        let x = W / 2.0 + noise2d(&seed, t * 0.15, 0.0) * W * 0.35;
        let y = H / 2.0 + noise2d(&(seed + 7), 0.0, t * 0.15) * H * 0.35;
        circle(r)
            .fill(Paint::radial([
                color.with_alpha(0.55),
                color.with_alpha(0.0),
            ]))
            .at(x, y)
            .blend(BlendMode::Screen)
    };
    group([
        ctx.background(Color::hex("#060814")),
        blob(1, violet().rotate_hue(hue_shift), 700.0),
        blob(2, cyan().rotate_hue(hue_shift), 600.0),
        blob(3, pink().rotate_hue(hue_shift), 500.0),
    ])
}

/// Drifting particles driven by deterministic noise.
fn particles(ctx: &FrameCtx, count: usize) -> Node {
    let t = ctx.time();
    (0..count)
        .map(|i| {
            let bx = random(&("px", i)) * W;
            let by = random(&("py", i)) * H;
            let dx = noise3d(&(i as u64), bx * 0.001, by * 0.001, t * 0.25) * 120.0;
            let dy =
                noise3d(&(i as u64 + 999), bx * 0.001, by * 0.001, t * 0.25) * 120.0 - t * 25.0;
            let r = 1.5 + random(&("pr", i)) * 3.5;
            let twinkle = 0.35 + 0.65 * (0.5 + 0.5 * (t * 2.0 + i as f64).sin());
            circle(r)
                .fill(Color::WHITE)
                .at(bx + dx, (by + dy).rem_euclid(H + 40.0) - 20.0)
                .opacity(twinkle * 0.8)
        })
        .collect::<Node>()
        .glow(cyan(), 6.0, 1.4)
}

/// Kinetic title: each glyph springs up with a stagger.
fn kinetic_title(ctx: &FrameCtx, s: &str, size: f64, delay: f64) -> Node {
    let (frame, fps) = (ctx.frame, ctx.fps);
    text(s)
        .font_size(size)
        .weight(800)
        .letter_spacing(size * 0.02)
        .fill(Paint::linear(90.0, [ink(), violet(), cyan()]))
        .per_glyph(move |g: &GlyphInfo| {
            let s = Spring::new()
                .config(SpringConfig::new(1.0, 170.0, 16.0))
                .delay(delay + g.index as f64 * 2.5)
                .at(frame, fps);
            GlyphStyle::default()
                .offset(0.0, (1.0 - s) * size * 0.9)
                .rotate((1.0 - s) * 25.0)
                .opacity(s.clamp(0.0, 1.0))
        })
}

fn logo(ctx: &FrameCtx) -> Node {
    let draw = ctx.ease(&[0.0, 45.0], &[0.0, 1.0], Easing::InOutCubic);
    let spin = ctx.spring(Spring::new().config(SpringConfig::gentle()).delay(20.0));
    group([
        regular_polygon(6, 110.0)
            .no_fill()
            .stroke(Paint::linear(45.0, [cyan(), violet()]), 6.0)
            .trim(0.0, draw)
            .rotate(30.0),
        star(5, 32.0, 70.0)
            .fill(Paint::radial([Color::WHITE, cyan()]))
            .scale(spin)
            .rotate(spin * 144.0)
            .glow(cyan(), 18.0, 1.0),
    ])
    .at(W / 2.0, H / 2.0 - 190.0)
}

fn intro(ctx: &FrameCtx) -> Node {
    let sub = ctx.ease(&[50.0, 80.0], &[0.0, 1.0], Easing::SMOOTH);
    let line = ctx.ease(&[40.0, 75.0], &[0.0, 1.0], Easing::InOutCubic);
    group([
        backdrop(ctx, 0.0),
        particles(ctx, 90),
        logo(ctx),
        kinetic_title(ctx, "DYNAMIC MOTION", 150.0, 15.0).at(W / 2.0, H / 2.0 + 40.0),
        line_shape(line).at(W / 2.0, H / 2.0 + 140.0),
        text("The video engine for professionals")
            .font_size(44.0)
            .fill(muted())
            .at(W / 2.0, H / 2.0 + 205.0 + (1.0 - sub) * 30.0)
            .opacity(sub),
    ])
}

fn line_shape(p: f64) -> Node {
    line(-360.0, 0.0, 360.0, 0.0)
        .stroke(Paint::linear(90.0, [cyan(), violet()]), 6.0)
        .trim(0.5 - p / 2.0, 0.5 + p / 2.0)
}

/// A glassy feature card.
fn card(icon: Node, title: &str, body: &str) -> Node {
    group([
        rounded_rect(500.0, 560.0, 36.0)
            .fill(Paint::linear(
                160.0,
                [
                    Color::hex("#1e293b").with_alpha(0.9),
                    Color::hex("#0f172a").with_alpha(0.9),
                ],
            ))
            .stroke(
                Paint::linear(135.0, [cyan().with_alpha(0.7), violet().with_alpha(0.2)]),
                2.0,
            )
            .shadow(Color::BLACK.with_alpha(0.55), 0.0, 30.0, 40.0),
        icon.at(0.0, -130.0),
        text(title)
            .font_size(44.0)
            .weight(700)
            .fill(ink())
            .at(0.0, 20.0),
        text(body)
            .font_size(28.0)
            .line_height(1.45)
            .max_width(400.0)
            .fill(muted())
            .at(0.0, 130.0),
    ])
}

fn features(ctx: &FrameCtx) -> Node {
    let heading = ctx.ease(&[0.0, 25.0], &[0.0, 1.0], Easing::SMOOTH);
    let t = ctx.time();
    let icons = [
        // Rendering: rotating gear-ish star.
        star(8, 46.0, 64.0)
            .fill(Paint::linear(45.0, [cyan(), violet()]))
            .rotate(t * 40.0),
        // Springs: bouncing ball on a line.
        group([
            line(-70.0, 60.0, 70.0, 60.0).stroke(muted(), 4.0),
            circle(26.0)
                .fill(Paint::radial([Color::WHITE, pink()]))
                .at(0.0, 30.0 - ((t * 3.0).sin().abs() * 70.0)),
        ]),
        // Motion blur: streaking bar.
        group(
            (0..5)
                .map(|i| {
                    rounded_rect(120.0 - i as f64 * 18.0, 14.0, 7.0)
                        .fill(violet().with_alpha(1.0 - i as f64 * 0.18))
                        .at(-(i as f64) * 10.0, -40.0 + i as f64 * 22.0)
                })
                .collect::<Vec<_>>(),
        )
        .blur(1.5),
    ];
    let data = [
        (
            "Native speed",
            "No browser. Multi-core CPU rasterizer, frames in milliseconds.",
        ),
        (
            "Real physics",
            "Closed-form springs, 30+ easings, keyframes and noise.",
        ),
        (
            "Pro finishing",
            "Motion blur, masks, blend modes, ProRes 4444 with alpha.",
        ),
    ];
    let cards: Node = icons
        .into_iter()
        .zip(data)
        .enumerate()
        .map(|(i, (icon, (title, body)))| {
            let s = ctx.spring(
                Spring::new()
                    .config(SpringConfig::new(1.0, 120.0, 14.0))
                    .delay(12.0 + i as f64 * 9.0),
            );
            card(icon, title, body)
                .at(
                    W / 2.0 + (i as f64 - 1.0) * 560.0,
                    H / 2.0 + 80.0 + (1.0 - s) * 500.0,
                )
                .rotate((1.0 - s) * (i as f64 - 1.0) * 12.0)
                .opacity(s.clamp(0.0, 1.0))
        })
        .collect();
    group([
        backdrop(ctx, 20.0),
        text("Built for motion designers who code")
            .font_size(64.0)
            .weight(700)
            .fill(ink())
            .at(W / 2.0, 150.0 - (1.0 - heading) * 40.0)
            .opacity(heading),
        cards,
    ])
}

fn chart(ctx: &FrameCtx) -> Node {
    let values = [38.0, 64.0, 52.0, 88.0, 73.0, 96.0];
    let labels = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"];
    let base_y = 860.0;
    let max_h = 520.0;
    let axis = ctx.ease(&[0.0, 30.0], &[0.0, 1.0], Easing::InOutCubic);
    let bars: Node = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let p = ctx.spring(
                Spring::new()
                    .config(SpringConfig::new(1.0, 90.0, 13.0))
                    .delay(20.0 + i as f64 * 7.0),
            );
            let h = (v / 100.0 * max_h * p).max(0.0);
            let x = 470.0 + i as f64 * 200.0;
            let shown = (v * p.min(1.0)).round();
            group([
                rect(120.0, h.max(0.01))
                    .radius(14.0)
                    .anchor(0.5, 1.0)
                    .fill(Paint::linear(0.0, [violet(), cyan()]))
                    .at(x, base_y)
                    .glow(cyan().with_alpha(0.6), 16.0, 0.8),
                text(format!("{shown}%"))
                    .font_size(34.0)
                    .weight(700)
                    .fill(ink())
                    .at(x, base_y - h - 36.0)
                    .opacity(p.clamp(0.0, 1.0)),
                text(labels[i])
                    .font_size(30.0)
                    .fill(muted())
                    .at(x, base_y + 40.0),
            ])
        })
        .collect();
    group([
        backdrop(ctx, 50.0),
        text("Data that moves")
            .font_size(72.0)
            .weight(800)
            .fill(ink())
            .at(W / 2.0, 140.0),
        line(330.0, base_y, 1590.0, base_y)
            .stroke(muted().with_alpha(0.6), 3.0)
            .trim(0.0, axis),
        bars,
    ])
}

fn outro(ctx: &FrameCtx) -> Node {
    let p = ctx.ease(&[5.0, 70.0], &[0.0, 1.0], Easing::InOutQuart);
    let c = vec2(W / 2.0, H / 2.0 - 60.0);
    let tag = ctx.ease(&[60.0, 90.0], &[0.0, 1.0], Easing::SMOOTH);
    group([
        backdrop(ctx, -35.0),
        particles(ctx, 60),
        circle(180.0)
            .no_fill()
            .stroke(Color::WHITE.with_alpha(0.08), 22.0)
            .pos(c),
        arc(180.0, 0.0, 360.0 * p)
            .stroke(Paint::sweep(0.0, [cyan(), violet(), pink(), cyan()]), 22.0)
            .pos(c)
            .glow(violet(), 20.0, 1.0),
        text(format!("{:.0}%", p * 100.0))
            .font_size(96.0)
            .weight(800)
            .fill(ink())
            .pos(c),
        text("Render anything.")
            .font_size(80.0)
            .weight(800)
            .fill(Paint::linear(90.0, [ink(), cyan()]))
            .at(W / 2.0, H - 230.0 + (1.0 - tag) * 40.0)
            .opacity(tag),
        text("github.com/MuhammadNoman76/dynamic-motion")
            .font_size(34.0)
            .fill(muted())
            .at(W / 2.0, H - 150.0)
            .opacity(tag),
    ])
}

fn showcase(ctx: &FrameCtx) -> Node {
    ctx.transitions()
        .scene(170.0, intro)
        .transition(Transition::wipe(Direction::FromRight, 30.0).feather(120.0))
        .scene(190.0, features)
        .transition(Transition::slide(Direction::FromBottom, 28.0).ease(Easing::InOutQuart))
        .scene(170.0, chart)
        .transition(Transition::iris(30.0))
        .scene(178.0, outro)
        .transition(Transition::fade(20.0))
        .build()
}

fn main() {
    App::new()
        .composition(
            Composition::new("Showcase", 1920, 1080, 60.0, 620, showcase)
                .describe("Four-scene promo: kinetic type, cards, chart, progress ring"),
        )
        .composition(
            Composition::new("Intro", 1920, 1080, 60.0, 170, intro)
                .describe("Just the intro scene"),
        )
        .composition(
            Composition::new("Square", 1080, 1080, 60.0, 170, |ctx| {
                // Same intro, re-framed for social media.
                group([intro(ctx).at(-420.0, 0.0)])
            })
            .describe("1:1 social cut of the intro"),
        )
        .run();
}
