# Dynamic Motion

**Programmatic video, rendered natively in Rust.**

Dynamic Motion is a motion-graphics and video engine. You describe a video as a pure function of time, either in Rust or as a JSON timeline. A native, multi-threaded rasterizer then renders it straight into FFmpeg. There is no headless browser and no GPU requirement, and every machine produces the same pixels.

```rust
use dynamic_motion::prelude::*;

fn main() {
    App::new()
        .composition(Composition::new("Hello", 1920, 1080, 60.0, 150, |ctx| {
            let pop = ctx.spring(Spring::new().config(SpringConfig::wobbly()));
            group([
                ctx.background(Paint::linear(135.0, [Color::hex("#0f172a"), Color::hex("#312e81")])),
                text("Hello, world").font_size(120.0).bold().pos(ctx.center()).scale(pop),
            ])
        }))
        .run();
}
```

```sh
cargo run --release                                   # live preview window
cargo run --release -- render Hello -o out/hello.mp4  # export
```

---

## Highlights

| | |
|---|---|
| **Fast native renderer** | Anti-aliased vector rasterizer on all CPU cores, with fixed-point gradient shading, reduced-resolution blurs and ordered dithering. No Chromium. |
| **Real typography** | HarfBuzz-grade shaping (rustybuzz) with ligatures, kerning and complex scripts. Per-character font fallback, wrapping, tracking, typewriter reveals and per-glyph animators. |
| **Motion toolkit** | Closed-form spring physics, 30+ easings and CSS `cubic-bezier`, keyframe tracks, multi-segment interpolation, Perlin noise and seeded randomness. |
| **Timeline primitives** | `sequence`, `series`, `looped`, `freeze` and `speed`, plus transition series (fade, slide, cover, wipe, zoom, iris, blur) with easing or spring timing. |
| **Compositing** | 17 blend modes, alpha, inverted and luma track mattes, gaussian blur, drop shadow, glow, color grading (brightness, contrast, saturation, hue, invert). |
| **Vector shapes** | Rect and rounded rect, ellipse, polygon, star, arc and SVG paths. Linear, radial and sweep gradients. Dashed strokes and **trim paths** for draw-on effects. |
| **Media** | PNG, JPEG and WebP images with mip-mapping. Frame-accurate video clips decoded through FFmpeg. Multi-track audio with trims, fades, loops and speed. |
| **Pro output** | H.264, H.265, VP9 (with alpha), AV1, ProRes 422 HQ, **ProRes 4444 with alpha**, GIF and PNG sequences. Correct BT.709 color tagging. |
| **Motion blur** | True sub-frame temporal super-sampling with a configurable shutter angle (`--motion-blur 16 --shutter 180`). |
| **Resolution independent** | Everything is vector: `--scale 2` renders a 1080p composition at 4K, and `--scale 0.5` gives fast drafts. |
| **Typed props** | `Composition::with_props::<P>` takes any `serde` struct. Override it at render time with `--props '{"title":"Hi"}'` and derive duration or size from props with `calculate_metadata`. |
| **No-code projects** | JSON timeline files with layers, keyframes, enter/exit presets and per-glyph text animation, all rendered by the `dmotion` CLI. |
| **Live preview** | A real-time player with background pre-rendering, a frame cache, a scrubbable timeline and snapshots. |

### Measured performance

Measured on an Intel Core Ultra 5 135U laptop (14 threads), release build. These figures are render-only (`bench` command), without encoding:

| Composition | Resolution | Throughput |
|---|---|---|
| `examples/projects/intro.json` (gradients, screen blend, per-glyph text, wipes) | 1920×1080 | **237 fps** |
| `examples/projects/quote.json` (typewriter text, shapes) | 1080×1080 | **1,927 fps** |
| `showcase` example (4 scenes: particles with glow, 3 shadowed cards, 6 glowing bars, kinetic type, transitions) | 1920×1080 | **36 fps** |

A full export of the 10-second showcase at 1080p60, including x264 encoding, takes about 30 seconds.

---

## Install

You need:

- **Rust** 1.85 or newer ([rustup.rs](https://rustup.rs))
- **FFmpeg** on your `PATH` for video export and video clips. PNG stills and PNG sequences work without it. Set `DMOTION_FFMPEG` / `DMOTION_FFPROBE` to use a specific binary.

```sh
# The CLI (JSON projects + scaffolding)
cargo install --git https://github.com/MuhammadNoman76/dynamic-motion dm-cli

# Start a new Rust video project
dmotion new my-video
cd my-video && cargo run --release
```

To use the library directly:

```toml
[dependencies]
dynamic-motion = { git = "https://github.com/MuhammadNoman76/dynamic-motion" }
```

---

## Two ways to make a video

### 1. Rust: full power

Every program built with `App` gets a complete CLI:

```text
<your-binary> list                                # compositions
<your-binary> preview [ID]                        # real-time player (default)
<your-binary> render  [ID] -o out.mp4 [options]   # export
<your-binary> still   [ID] --frame 120 -o f.png   # single frame
<your-binary> bench   [ID] --frames 240           # render speed
<your-binary> fonts                               # available font families
```

Render options: `--codec h264|h265|vp9|av1|prores|prores4444|gif|png`, `--crf N`, `--preset slow`, `--frames 0-89`, `--scale 2`, `-j 8`, `--motion-blur [samples]`, `--shutter 180`, `--transparent`, `--props JSON|file`, `--no-audio`.

### 2. JSON: no code

```sh
dmotion init intro.json
dmotion preview intro.json
dmotion render intro.json -o out/intro.mp4
```

```json
{
  "width": 1920, "height": 1080, "fps": 30, "duration": 5, "timeUnit": "seconds",
  "background": "#0b1020",
  "audio": [{ "src": "music.mp3", "volume": 0.8, "fadeOut": 1 }],
  "layers": [
    { "type": "text", "text": "DYNAMIC MOTION", "size": 140, "weight": 800,
      "fill": { "linear": { "angle": 90, "colors": ["#e0e7ff", "#67e8f9"] } },
      "animate": { "type": "rise", "stagger": 0.04 },
      "exit": { "type": "blur", "duration": 0.5 } },
    { "type": "rect", "width": 520, "height": 6, "radius": 3, "fill": "#67e8f9",
      "position": [960, 600], "start": 0.6, "enter": { "type": "wipe", "duration": 0.6 } }
  ]
}
```

- **Layer types:** `rect`, `ellipse`, `circle`, `polygon`, `star`, `path`, `text`, `image`, `video`, `group`.
- **Animatable properties:** any numeric or vector property can be a constant or a keyframe list, such as `[{ "t": 0, "v": [0, 540] }, { "t": 1, "v": [960, 540], "ease": "easeOutBack" }]`. Keyframe times are relative to the layer's `start`.
- **Enter/exit presets:** `fade`, `slideUp`, `slideDown`, `slideLeft`, `slideRight`, `scale`, `pop`, `blur`, `rotate`, `wipe`.
- **Text animators:** `rise`, `fade`, `pop`, `wave`, `spin`, set with `stagger` and `duration`.

See [`examples/projects/`](examples/projects) for an intro, a broadcast lower third with transparency, and a social-media quote card. Unknown keys produce warnings, so typos don't fail silently.

---

## The Rust API in 5 minutes

### Compositions and frames

A composition is `Fn(&FrameCtx) -> Node`. `FrameCtx` gives you `frame` (it can be fractional during motion blur), `fps`, `width`, `height`, `duration`, and helpers like `time()`, `progress()`, `center()` and `secs(2.0)`.

```rust
Composition::new("Id", 1920, 1080, 30.0, 300, scene)
    .background(Color::TRANSPARENT)   // alpha exports
    .audio(AudioTrack::new("music.mp3").volume(0.8).fade_out(30.0))
    .font("assets/Inter-Bold.ttf")
    .describe("What this is")
```

### Nodes

```rust
rect(400.0, 200.0).radius(24.0).fill(Color::hex("#6366f1"))
circle(80.0).stroke(Color::WHITE, 6.0).no_fill()
star(5, 40.0, 90.0)
arc(120.0, 0.0, 360.0 * progress)            // progress rings
path("M0 0 C 50 -80 150 80 200 0")           // SVG path data
text("Hello").font("Inter").font_size(96.0).weight(800).letter_spacing(4.0)
image("logo.png").width(320.0)
ctx.video("clip.mp4").size(1920.0, 1080.0).fit(Fit::Cover)
group([a, b, c])                             // or .collect::<Node>()
```

Transforms compose: `.at(x, y)`, `.offset(dx, dy)`, `.scale(s)`, `.rotate(deg)`, `.skew(x, y)`, `.anchor(0.5, 0.5)` and `.pivot(x, y)`. Primitives are centred on their position.

Compositing: `.opacity(o)`, `.blend(BlendMode::Screen)`, `.blur(r)`, `.shadow(color, dx, dy, blur)`, `.glow(color, r, strength)`, `.brightness(1.2)`, `.saturate(0.0)`, `.mask(node)`, `.mask_inverted(node)` and `.mask_luma(node)`.

### Animation

```rust
let x  = ctx.interpolate(&[0.0, 30.0], &[0.0, 500.0]);                // clamped
let o  = ctx.ease(&[0.0, 20.0, 80.0, 100.0], &[0.0, 1.0, 1.0, 0.0], Easing::InOutCubic);
let s  = ctx.spring(Spring::new().config(SpringConfig::wobbly()).delay(10.0));
let y  = Track::new(0.0).key(30.0, 200.0).ease(Easing::OutBack).hold(20.0).key(80.0, 0.0).at(ctx.frame);
let c  = Color::hex("#22d3ee").mix(Color::hex("#a78bfa"), t);        // perceptual (Oklab)
let n  = noise3d("seed", x * 0.01, y * 0.01, ctx.time());             // organic motion
let r  = random(&("particle", i));                                    // deterministic
```

Per-glyph text animation:

```rust
text("STAGGER").per_glyph(move |g| {
    let s = Spring::new().delay(g.index as f64 * 2.0).at(frame, fps);
    GlyphStyle::default().offset(0.0, (1.0 - s) * 60.0).opacity(s)
})
```

### Time

```rust
ctx.sequence(30.0, 60.0, |c| scene_b(c))     // local time starts at 0
ctx.series().then(90.0, intro).then(120.0, body).build()
ctx.transitions()
    .scene(170.0, intro)
    .transition(Transition::wipe(Direction::FromRight, 30.0).feather(120.0))
    .scene(190.0, features)
    .transition(Transition::slide(Direction::FromBottom, 28.0).spring(SpringConfig::stiff()))
    .scene(170.0, outro)
    .build()
ctx.looped(60.0, |c| spinner(c));
```

### Typed props

```rust
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Props { title: String, items: Vec<f64> }

Composition::with_props("Chart", 1920, 1080, 30.0, 300, |ctx, p: &Props| chart(ctx, p))
    .calculate_metadata(|p: &Props, meta| meta.duration = 60 + p.items.len() as u32 * 20)
```

```sh
cargo run --release -- render Chart --props data.json
```

### Run the examples

```sh
cargo run --release --example hello
cargo run --release --example showcase                          # preview
cargo run --release --example showcase -- render --motion-blur  # export with motion blur
```

---

## Preview controls

| Key | Action |
|---|---|
| `Space` | Play / pause |
| `←` / `→` | Step one frame (hold `Shift` to step 10) |
| `Home` / `End` | Jump to first / last frame |
| `L` | Toggle looping |
| `S` | Save the current frame at full resolution to `out/` |
| Click/drag bar | Scrub |
| `Esc` | Quit |

---

## How it compares to Remotion

Remotion pioneered "videos as code" with React. Dynamic Motion takes the same core idea, where a frame is a pure function of time, and builds it on a different foundation.

| | Remotion | Dynamic Motion |
|---|---|---|
| Authoring | React / TSX + CSS | Rust API, or JSON timelines with no code |
| Renderer | Headless Chromium screenshots | Native Rust rasterizer, no browser |
| Distribution | Node.js + Chromium | One self-contained binary + FFmpeg |
| Motion blur | Component-based (trail / camera blur) | Built-in temporal super-sampling with shutter angle, applied to everything |
| Resolution scaling | `--scale` | `--scale` (vector all the way down) |
| Alpha output | ProRes 4444, VP8/VP9 | ProRes 4444, VP9, PNG, GIF |
| Licensing | Remotion license, company license for larger teams | Apache-2.0 |

Remotion currently has things Dynamic Motion does not, and they are on the roadmap below. These include the whole web ecosystem (HTML/CSS layout, any npm package, three.js), Lottie, the browser `<Player>`, the Studio GUI with props editing, serverless rendering (Lambda / Cloud Run), and hot reload.

## Roadmap

- [ ] Hot-reload preview (`dmotion dev`) and props editor
- [ ] Timeline editor GUI for JSON projects
- [ ] GPU backend (wgpu / vello) for real-time 4K preview
- [ ] Full bidirectional text (mixed RTL/LTR lines), color emoji
- [ ] Lottie and SVG file import
- [ ] Waveform / audio-reactive helpers, captions and subtitles
- [ ] Distributed rendering (split frame ranges across machines)
- [ ] WASM build and web player

## Architecture

```text
crates/
  dm-core         animation math: interpolate, easing, springs, keyframes, noise, color
  dm-scene        scene graph, builders, FrameCtx, sequences, transitions, compositions
  dm-render       tiny-skia rasterizer, text shaping, images, video decode, effects
  dm-export       parallel frame pipeline, FFmpeg encoders, audio mixing
  dm-preview      real-time preview window
  dynamic-motion  facade crate: prelude, App CLI, JSON projects, templates
  dm-cli          the `dmotion` binary
```

Rendering pipeline: worker threads pull frame numbers and evaluate the scene function. They rasterize the frame, with layers used only where effects, masks or group opacity need them. A reorder buffer then streams frames in order into FFmpeg's stdin, and a bounded in-flight window keeps memory flat for long renders.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

## License

Apache-2.0. See [LICENSE](LICENSE).
