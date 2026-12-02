# Dynamic Motion

**Videos written in code and rendered natively, in React, Rust or JSON.**

Dynamic Motion is a motion-graphics and video engine. You describe a video as a function of the current frame. A native, multi-threaded rasterizer written in Rust draws it and streams the frames into FFmpeg. A browser is involved only for the layers where you ask for one.

```tsx
import { Background, Composition, Text, linearGradient, registerRoot, spring,
         useCurrentFrame, useVideoConfig } from 'dynamic-motion';

function Hello({ title }: { title: string }) {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  return (
    <>
      <Background fill={linearGradient(135, ['#0f172a', '#312e81'])} />
      <Text x={width / 2} y={height / 2} fontSize={120} fontWeight={800}
            scale={spring({ frame, fps, config: { damping: 9 } })}>
        {title}
      </Text>
    </>
  );
}

registerRoot(() => (
  <Composition id="Hello" component={Hello} width={1920} height={1080} fps={60}
               durationInFrames={150} defaultProps={{ title: 'Hello, world' }} />
));
```

```sh
dmotion dev src/index.tsx                         # live preview, reloads as you edit
dmotion render src/index.tsx -o out/hello.mp4     # export
```

The same video in Rust:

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

---

## Highlights

| | |
|---|---|
| **React and TypeScript** | `<Composition>`, `<Sequence>`, `useCurrentFrame()`, `spring()` and `interpolate()` work like they do in Remotion. A custom React renderer turns your components into a scene tree; the native engine draws it. No browser renders your frames. |
| **HTML layers** | `<Html>` (or `ctx.html(...)`, or a JSON `html` layer) puts real web content in the video: flexbox, grid, web fonts, emoji, right-to-left text, SVG. It is composited like any other layer, and CSS animations follow the timeline frame by frame. Only that layer uses the browser. |
| **Any React library** | `webComponent()` renders a component with react-dom in a real browser, as a layer or as the whole composition (`renderer="browser"`). Ready-made `<Lottie>`, `<Rive>` and `<ThreeCanvas>`, all driven by the frame. |
| **Captions** | `<Captions>` with word highlighting, SRT and WebVTT import, and converters for Whisper transcripts. |
| **Agent skill** | A skill that teaches coding agents (Claude Code and others that read `SKILL.md`) to make videos with it: `npx dmotion skill install`. |
| **Fast native renderer** | Anti-aliased vector rasterizer on all CPU cores, with fixed-point gradient shading, reduced-resolution blurs and ordered dithering. |
| **Sound that follows the picture** | Video clips bring their own soundtrack. Sounds live in the scene like pictures do, so sequences, loops and speed changes apply to them. Volume is a function of the frame. |
| **Hot reload** | `dmotion dev` reloads React and JSON projects as you save, and rebuilds and restarts Rust projects, keeping the playhead where it was. |
| **Real typography** | HarfBuzz-grade shaping (rustybuzz) with ligatures and kerning, per-character font fallback, wrapping, tracking, typewriter reveals and per-glyph animation. Google Fonts by name. |
| **Motion toolkit** | Closed-form spring physics, 30+ easings and CSS `cubic-bezier`, keyframe tracks, multi-segment interpolation, Perlin noise and seeded randomness. |
| **Timeline primitives** | Sequences, series, loops, freezes and speed changes, plus transition series (fade, slide, cover, wipe, zoom, iris, blur) with easing or spring timing. |
| **Compositing** | 17 blend modes, alpha, inverted and luma mattes, gaussian blur, drop shadow, glow, color grading. |
| **Vector shapes** | Rectangles, ellipses, polygons, stars, arcs and SVG paths. Linear, radial and sweep gradients. Dashed strokes and trim paths for draw-on effects. |
| **Media** | PNG, JPEG and WebP images, frame-accurate video clips, audio. Sources can be files or URLs (downloaded once and cached). |
| **Pro output** | H.264, H.265, VP9 (with alpha), AV1, ProRes 422 HQ, ProRes 4444 with alpha, GIF and PNG sequences. BT.709 color tagging. |
| **Motion blur** | Sub-frame temporal super-sampling with a configurable shutter angle, applied to everything (`--motion-blur 16 --shutter 180`). React components receive fractional frames. |
| **Resolution independent** | `--scale 2` renders a 1080p composition at 4K; `--scale 0.5` gives fast drafts. |
| **Audio-reactive visuals** | `AudioData` gives Rust scenes the waveform, loudness and spectrum of a sound at any time. |

### Measured performance

Measured on an Intel Core Ultra 5 135U laptop (14 threads), release build.

| Composition | Resolution | Speed |
|---|---|---|
| `examples/projects/intro.json`, render only | 1920×1080 | **299 fps** |
| React `Hello` (`examples/react`), render only | 1280×720 | **315 fps** |
| React `Hello`, full export with x264 | 1280×720 | **122 fps** |
| React `Hello`, full export with 8× motion blur | 1280×720 | 25 fps |
| React `Showcase`: 4 scenes with glows, shadows and blurs, one of them with an animated HTML layer; full export | 1920×1080 | 26 fps |
| `examples/projects/web-card.json`: every frame of an HTML layer captured from the browser; full export | 1920×1080 | 16 fps |
| React `WebShowcase`: a react-dom dashboard, a three.js scene and a Lottie animation as three browser layers, plus native captions; full export | 1920×1080 | 10 fps |

Evaluating a React tree takes well under a millisecond per frame, so React projects render at the speed of the native engine. Frames of an *animated* HTML layer or web component cost a browser capture each (tens of milliseconds); a static HTML layer is captured once and reused. That is the trade to keep in mind: native layers are fast, browser layers render at about the speed Remotion does.

---

## Install

### React projects

No Rust needed. Start a project, or add the package to an existing one:

```sh
npx dynamic-motion new my-video --react      # scaffold a React + TypeScript project
cd my-video && npm install && npm run dev

npm install dynamic-motion react             # or: add it to a project you already have
```

The package's `dmotion` command downloads the renderer built for your platform the first time you use it (Windows x64, Linux x64, macOS on Apple silicon and Intel), checks it against the checksum shipped in the package, and keeps it in your user cache. Everything else stays the same: `npx dmotion dev src/index.tsx`, `npx dmotion render ...`.

You also need:

- **Node.js** 18 or newer.
- **FFmpeg** on your `PATH` for video export, video clips and sound. PNG stills and PNG sequences work without it. `DMOTION_FFMPEG` / `DMOTION_FFPROBE` select a specific binary.
- **Chrome, Chromium or Edge**, for HTML layers and web components only. Whatever is installed is used; `DMOTION_CHROME` selects a specific one.

### Rust and JSON projects, or building from source

The same prebuilt programs are attached to every [release](https://github.com/MuhammadNoman76/dynamic-motion/releases). To build it yourself you need **Rust** 1.85 or newer ([rustup.rs](https://rustup.rs)):

```sh
cargo install --git https://github.com/MuhammadNoman76/dynamic-motion dm-cli

dmotion new my-video              # a Rust video project
dmotion init intro.json           # a JSON timeline
```

A `dmotion` built inside a checkout finds the React SDK in [`packages/react`](packages/react) by itself, so the bundled example runs without `npm install`:

```sh
cargo run --release -p dm-cli -- dev examples/react/src/index.tsx Showcase
```

---

## React

A project is an entry file that calls `registerRoot` with a component rendering `<Composition>` elements. Every command takes that file:

```sh
dmotion dev     src/index.tsx [id]                # live preview with hot reload
dmotion render  src/index.tsx [id] -o out.mp4     # export
dmotion still   src/index.tsx [id] --frame 60     # one frame as PNG
dmotion list    src/index.tsx                     # compositions
dmotion render  src/index.tsx Chart --props '{"title": "Q3"}'
```

### Coming from Remotion

The timing model and the function signatures are the same, so most animation code ports unchanged. What changes is what you draw with: native nodes instead of `<div>`s.

| Remotion | Dynamic Motion |
|---|---|
| `Composition`, `Still`, `Folder`, `registerRoot` | same |
| `useCurrentFrame`, `useVideoConfig` | same |
| `Sequence`, `Series`, `Loop`, `Freeze` | same, plus `Speed` |
| `interpolate`, `interpolateColors`, `spring`, `measureSpring`, `Easing`, `random` | same signatures |
| `TransitionSeries`, `fade()`, `slide()`, `wipe()`, `linearTiming()`, `springTiming()` | same, plus `cover()`, `zoom()`, `iris()`, `blur()` |
| `delayRender`, `continueRender`, `cancelRender`, `calculateMetadata`, `getInputProps`, `staticFile` | same |
| `<Img>`, `<Video>` / `<OffthreadVideo>`, `<Audio>` | same names; `volume` accepts a function of the frame |
| `<AbsoluteFill>`, `<div>`, CSS | native `<Group>`, `<Rect>`, `<Text>`, ...; or keep them as they are inside `<Html>`, a `webComponent()` or a `renderer="browser"` composition |
| `@remotion/lottie`, `@remotion/rive`, `@remotion/three` | `<Lottie>`, `<Rive>`, `<ThreeCanvas>` |
| `@remotion/captions` | `<Captions>`, `createCaptionPages`, `parseSrt`, `whisperToCaptions` |
| `@remotion/google-fonts` | `loadGoogleFont('Inter', { weights: [400, 800] })` |
| `@remotion/noise`, `@remotion/shapes`, `@remotion/paths` | `noise2D`/`noise3D`, `<Star>`/`<Polygon>`/`<Arc>`, `<Path d>` with `trimEnd` |

### Nodes

```tsx
<Group x={960} y={540} rotation={8} opacity={0.9} blend="screen">
  <Rect width={400} height={200} radius={24} fill="#6366f1" shadow={{ y: 12, blur: 30 }} />
  <Circle radius={80} fill={null} stroke="#fff" strokeWidth={6} />
  <Arc radius={120} sweep={360} trimEnd={progress} stroke="#22d3ee" strokeWidth={16} />
  <Path d="M0 0 C 50 -80 150 80 200 0" stroke="#fff" strokeWidth={4} fill={null} />
  <Text fontFamily="Inter" fontSize={96} fontWeight={800} letterSpacing={4}>Hello</Text>
  <Image src={staticFile('logo.png')} width={320} radius={16} />
  <Video src="clip.mp4" width={1920} height={1080} fit="cover" volume={0.5} />
</Group>
```

Every node takes `x`, `y`, `scale`, `rotation`, `skewX`/`skewY`, `anchor`, `opacity`, `blend`, `blur`, `shadow`, `glow`, `brightness`, `contrast`, `saturate`, `hueRotate`, `grayscale`, `invert` and `visible`. Shapes and text take `fill` (a color or `linearGradient`/`radialGradient`/`sweepGradient`), `stroke`, `strokeWidth`, `dash` and trim props. Shapes, text, images and video are centred on their position; groups place their children relative to their own origin.

Animate every letter on its own, with real shaping intact:

```tsx
<Text fontSize={140} glyph={({ index }) => {
  const t = spring({ frame: frame - index * 2, fps });
  return { y: (1 - t) * 80, opacity: t };
}}>
  STAGGER
</Text>
```

Masks are a child of the group they clip:

```tsx
<Group>
  <Mask><Circle x={960} y={540} radius={300} /></Mask>
  <Image src="photo.jpg" x={960} y={540} />
</Group>
```

### Testing components

`renderFrame` evaluates one frame and returns the scene tree, without a renderer:

```tsx
const scene = await renderFrame(Hello, { frame: 30, props: { title: 'Hi' } });
expect(scene.children[1].text).toBe('Hi');
```

---

## HTML layers

When you want what a browser does well (CSS layout, web typography, emoji, mixed-direction text, an existing web component), make that part an HTML layer. Everything else in the frame stays native.

```tsx
<Html css={`
  .row  { height: 100%; display: flex; align-items: center; justify-content: center; gap: 32px; }
  .card { padding: 32px 40px; border-radius: 24px; background: #ffffff14; color: white;
          font: 600 36px system-ui; animation: rise 0.6s both; }
  @keyframes rise { from { opacity: 0; transform: translateY(40px); } }
`}>
  <div className="row">
    <div className="card">🎬 Laid out by a browser</div>
    <div className="card">خوش آمدید</div>
  </div>
</Html>
```

```rust
ctx.html("<div class='card'>Hello</div>").css(".card { display: grid; place-items: center; height: 100% }")
```

```json
{ "type": "html", "html": "<div class='card'>Hello</div>", "css": ".card { ... }", "start": 0.5 }
```

- **The page's clock is the timeline.** CSS animations and transitions, the Web Animations API, `requestAnimationFrame`, `performance.now()` and `Date` all follow the frame being rendered. Ordinary web animations render frame-accurately, in any order, identically on every run. Remotion asks you not to use CSS animations for this reason; here they just work.
- **It is a layer.** Move, scale, mask, blur and blend it like any node, with native nodes below and above.
- **Static pages are captured once.** If nothing in the page animates, one capture serves every frame. Pass `animated` to override the detection.
- **Scripts get the frame.** `window.dmotion` holds `{frame, fps, time, durationInFrames, width, height, props}` and a `dmotion:frame` event fires before each capture.
- `tailwind` loads Tailwind's browser build, `stylesheets` links CSS files, `head` adds anything else, and `src` loads a page or URL instead of children.

The browser is found automatically (Chrome, Chromium or Edge) and started on first use. On Linux in a container set `DMOTION_CHROME_NO_SANDBOX=1`.

---

## Web components: any React library, anywhere in the frame

`<Html>` takes markup. When a component needs a living DOM (refs, effects, a canvas, WebGL, or an npm package built for the browser) make it a web component. It is rendered by react-dom in a real browser and becomes a layer, the whole frame by default:

```tsx
import { ResponsiveContainer, LineChart, Line } from 'recharts';      // any React library

const Chart = webComponent('Chart', ({ data }: { data: Point[] }) => {
  const frame = useCurrentFrame();                                   // same hooks
  return (
    <ResponsiveContainer>
      <LineChart data={data.slice(0, Math.ceil(frame / 3))}><Line dataKey="value" /></LineChart>
    </ResponsiveContainer>
  );
});

<Background fill="#0f172a" />                                        {/* native */}
<Chart data={sales} layer={{ width: 900, height: 500, x: 960, y: 600 }} />
<Text x={960} y={160} fontSize={72}>Sales</Text>                     {/* native, on top */}
```

A whole composition can be drawn by the browser, which is how existing Remotion compositions run:

```tsx
<Composition id="Promo" component={Promo} renderer="browser" width={1920} height={1080} fps={30} durationInFrames={300} />
```

- Inside, `useCurrentFrame`, `useVideoConfig`, `Sequence`, `Series`, `interpolate`, `spring`, `delayRender` and `<AbsoluteFill>` work as usual. Libraries that animate with `requestAnimationFrame` or the clock follow the timeline.
- **One vocabulary on both sides.** `<Rect>`, `<Circle>`, `<Path>`, `<Text>`, `<Group>`, `<Image>` and the other native nodes also work inside, with the same props and coordinates; there the browser draws them with SVG and CSS. A component can be written once and used natively or in the browser. The pictures are close, not pixel-identical: text is shaped by the browser, sweep gradients fall back to a solid color, and `<Mask>` supports a single rectangle or circle.
- **Sound and video.** `<Audio>` and `<Video>` placed inside are part of the soundtrack, with sequences and per-frame volume, and `<Video>` plays as a real video element positioned frame by frame. The exporter asks the browser which sounds each layer declares; pass `layer={{ silent: true }}` for layers without sound to skip that.
- Props travel to the browser as JSON: pass data, not functions. `layer` positions and composites the result (`x`, `y`, `width`, `height`, `opacity`, `blur`, `blend`, ...).
- Needs `react-dom` in the project.

### Lottie, Rive, three.js

```tsx
<Lottie src="confetti.json" loop layer={{ width: 600, height: 600, x: 960, y: 400 }} />
<Rive src="hero.riv" animation="idle" layer={{ width: 800, height: 600 }} />
<Rive src="car.riv" stateMachine="bumpy" triggers={{ bump: [20, 50] }} inputs={{ speed: 2 }} />

const Globe = webComponent('Globe', () => (
  <ThreeCanvas
    camera={{ position: [0, 0, 4] }}
    onCreate={({ THREE, scene }) => { scene.add(new THREE.Mesh(new THREE.SphereGeometry(1, 64, 64), material)); }}
    onFrame={({ scene, time }) => { scene.rotation.y = time * 0.6; }}
  />
));
```

All three are positioned by the video's frame, never by the wall clock, so they render identically every time. Install what you use: `lottie-web`, `@rive-app/canvas`, `three`. react-three-fiber works inside a web component without a wrapper. Rive state machines are simulated one video frame at a time from the start of the layer, with `inputs` held and `triggers` fired at the frames you give, so every render is the same.

### Captions

```tsx
import transcript from './transcript.json';      // whisper.cpp or OpenAI output
import subtitles from './subtitles.srt';         // or an .srt / .vtt file

<Captions captions={whisperToCaptions(transcript)} x={960} y={900} fontSize={64}
          highlightColor="#facc15" highlightScale={1.1} stroke="#020617" strokeWidth={10} />
<Captions captions={parseSrt(subtitles)} x={960} y={900} />
```

`<Captions>` draws native text with the spoken word highlighted. `createCaptionPages` groups words into pages (one word at a time, or whole sentences), `useCaption` gives you the current page and word to build your own look, and `parseSrt`, `parseVtt` and `serializeSrt` read and write subtitle files.

To get captions from speech:

```sh
dmotion transcribe talk.mp4                       # writes talk.captions.json, one caption per word
dmotion transcribe talk.mp4 --language ur --model small --srt talk.srt
```

```tsx
import captions from './talk.captions.json';
<Captions captions={captions} x={960} y={900} />
```

`transcribe` runs [whisper.cpp](https://github.com/ggml-org/whisper.cpp) locally; nothing is uploaded. The model is downloaded on first use. On 64-bit Windows the whisper.cpp program is downloaded too; on macOS and Linux install it first (`brew install whisper-cpp`) or point `DMOTION_WHISPER` at it. Transcripts from elsewhere work as well: pass whisper.cpp or OpenAI JSON through `whisperToCaptions`.

---

## For AI agents: the skill

The package ships an agent skill: a folder with a `SKILL.md` that tells a coding agent how to set up a project, which rules avoid the common mistakes, the API, tested recipes, and how to check its own work by rendering stills. Install it where your agent looks for skills:

```sh
npx dmotion skill install             # ./.claude/skills/dynamic-motion (this project)
npx dmotion skill install --global    # ~/.claude/skills/dynamic-motion (all projects)
npx dmotion skill install --dir DIR   # DIR/dynamic-motion, for other agents
```

After that, asking the agent for "a 10 second intro video for my product" is enough for it to pick the skill up. The source is in [`skills/dynamic-motion`](skills/dynamic-motion), in the standard layout, so tools that install skills from a GitHub repository can use it too. Every example in the skill is rendered in CI (`node skills/check-examples.mjs`), so what it teaches keeps working.

---

## Sound

```tsx
<Sequence from={30}>
  <Audio src="music.mp3" volume={(f) => interpolate(f, [0, 30], [0, 1], { extrapolateRight: 'clamp' })} />
</Sequence>
<Video src="interview.mp4" volume={speaking ? 1 : 0.2} />
```

```rust
ctx.audio("music.mp3").volume(ctx.interpolate(&[0.0, 30.0], &[0.0, 1.0]))   // in the scene
ctx.video("clip.mp4").muted()                                              // clips play their sound by default
Composition::new(..).audio(AudioTrack::new("voice.wav").at(45.0).fade_out(30.0))
AudioTrack::new("music.mp3").volume(Animated::Keyframes(Track::new(1.0).key(60.0, 1.0).key(75.0, 0.25)))
```

The exporter follows every sound and video clip through the timeline and mixes natively at 48 kHz with one gain value per video frame, interpolated per sample. Because sounds are part of the scene, `Sequence`, `Loop`, `Speed` and partial renders (`--frames 120-299`) keep them in sync without extra work.

For audio-reactive visuals in Rust:

```rust
let music = AudioData::open("music.mp3")?;
let bars = music.spectrum(ctx.time(), 32);        // 32 bands, 0..=1, bass first
let level = music.amplitude(ctx.time(), 0.05);    // loudness
```

## Assets and fonts

- Any `src` can be a path (relative to the entry file or JSON project), an imported file (`import logo from './logo.png'`), `staticFile('logo.png')` from `public/`, or an `https://` URL. URLs are downloaded once into a cache (`DMOTION_CACHE_DIR` moves it), so later renders work offline.
- Google Fonts: `loadGoogleFont('Inter', { weights: [400, 800] })` in React, `.google_font("Inter", &[400, 800])` in Rust, `"googleFonts": ["Inter:400,800"]` in JSON. Font files: `loadFont(src)`, `.font(path)`, `"fonts": [...]`.

---

## Rust

Every program built with `App` gets a complete CLI:

```text
<your-binary> list                                # compositions
<your-binary> preview [ID]                        # real-time player (default)
<your-binary> render  [ID] -o out.mp4 [options]   # export
<your-binary> still   [ID] --frame 120 -o f.png   # single frame
<your-binary> bench   [ID] --frames 240           # render speed
```

Render options: `--codec h264|h265|vp9|av1|prores|prores4444|gif|png`, `--crf N`, `--preset slow`, `--frames 0-89`, `--scale 2`, `-j 8`, `--motion-blur [samples]`, `--shutter 180`, `--transparent`, `--props JSON|file`, `--no-audio`. They are the same for React and JSON projects.

Run `dmotion dev` in the project directory to rebuild and restart the preview whenever a source file changes.

```toml
[dependencies]
dynamic-motion = { git = "https://github.com/MuhammadNoman76/dynamic-motion" }
```

### Compositions and frames

A composition is `Fn(&FrameCtx) -> Node`. `FrameCtx` gives you `frame` (fractional during motion blur), `fps`, `width`, `height`, `duration`, and helpers like `time()`, `progress()`, `center()` and `secs(2.0)`.

```rust
Composition::new("Id", 1920, 1080, 30.0, 300, scene)
    .background(Color::TRANSPARENT)   // alpha exports
    .audio(AudioTrack::new("music.mp3").volume(0.8).fade_out(30.0))
    .google_font("Inter", &[400, 800])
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
image("https://example.com/logo.png").width(320.0)
ctx.video("clip.mp4").size(1920.0, 1080.0).fit(Fit::Cover)
ctx.html("<h1>Web content</h1>")
group([a, b, c])                             // or .collect::<Node>()
```

Transforms compose: `.at(x, y)`, `.offset(dx, dy)`, `.scale(s)`, `.rotate(deg)`, `.skew(x, y)`, `.anchor(0.5, 0.5)` and `.pivot(x, y)`.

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

### Time

```rust
ctx.sequence(30.0, 60.0, |c| scene_b(c))     // local time starts at 0
ctx.series().then(90.0, intro).then(120.0, body).build()
ctx.transitions()
    .scene(170.0, intro)
    .transition(Transition::wipe(Direction::FromRight, 30.0).feather(120.0))
    .scene(190.0, features)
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
cargo run --release --example showcase                          # preview
cargo run --release --example showcase -- render --motion-blur  # export with motion blur
```

---

## JSON

```sh
dmotion init intro.json
dmotion dev intro.json            # reloads when you save
dmotion render intro.json -o out/intro.mp4
```

```json
{
  "width": 1920, "height": 1080, "fps": 30, "duration": 5, "timeUnit": "seconds",
  "background": "#0b1020",
  "googleFonts": ["Poppins:500,800"],
  "layers": [
    { "type": "text", "text": "DYNAMIC MOTION", "font": "Poppins", "size": 140, "weight": 800,
      "fill": { "linear": { "angle": 90, "colors": ["#e0e7ff", "#67e8f9"] } },
      "animate": { "type": "rise", "stagger": 0.04 },
      "exit": { "type": "blur", "duration": 0.5 } },
    { "type": "video", "src": "clip.mp4", "start": 1, "volume": [{ "t": 0, "v": 0 }, { "t": 1, "v": 1 }] },
    { "type": "audio", "src": "music.mp3", "volume": 0.6 },
    { "type": "html", "html": "<div class='badge'>NEW</div>", "css": ".badge { ... }", "start": 2 }
  ]
}
```

- **Layer types:** `rect`, `ellipse`, `circle`, `polygon`, `star`, `path`, `text`, `image`, `video`, `audio`, `html`, `group`.
- **Animatable properties:** any numeric or vector property can be a constant or a keyframe list, such as `[{ "t": 0, "v": [0, 540] }, { "t": 1, "v": [960, 540], "ease": "easeOutBack" }]`. Keyframe times are relative to the layer's `start`.
- **Enter/exit presets:** `fade`, `slideUp`, `slideDown`, `slideLeft`, `slideRight`, `scale`, `pop`, `blur`, `rotate`, `wipe`.
- **Text animators:** `rise`, `fade`, `pop`, `wave`, `spin`, set with `stagger` and `duration`.

See [`examples/projects/`](examples/projects) for an intro, a broadcast lower third with transparency, a social-media quote card and a card layout built from an HTML layer. Unknown keys produce warnings, so typos don't fail silently.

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

With `dmotion dev` the preview swaps in the new version of the project when you save and stays on the current frame. Build errors and failing components are shown in the window; fix the code and it recovers.

---

## How it compares to Remotion

Remotion pioneered "videos as code" with React, and it renders every frame by taking a screenshot of a headless browser. Dynamic Motion keeps the authoring model and changes the foundation: frames are drawn natively, and the browser is one optional kind of layer.

| | Remotion | Dynamic Motion |
|---|---|---|
| Authoring | React / TSX | React / TSX, Rust, or JSON |
| What draws a frame | Headless Chromium, every frame | Native rasterizer; Chromium only for `<Html>` layers |
| HTML and CSS | Everything is HTML/CSS | Native by default; any layer, or a whole composition, can be HTML/CSS |
| React libraries that need a DOM | Anywhere | In `webComponent()` layers and `renderer="browser"` compositions |
| Lottie, Rive, three.js, captions | Separate packages | Built into the SDK |
| Speech to captions | Installs and runs whisper.cpp | `dmotion transcribe` (whisper.cpp) |
| CSS animations | Not supported (not frame-synced) | Follow the timeline automatically in HTML layers |
| Per-letter text animation | Split text into elements by hand | `glyph` callback, shaping stays intact |
| Motion blur | Per-component trail / camera blur | Temporal super-sampling with shutter angle, on everything |
| Sound | `<Audio>`, `<Video>`, per-frame volume | The same, mixed natively |
| Fonts and assets | Google Fonts package, remote assets | Google Fonts by name, URL assets, cached for offline use |
| Hot reload | Studio with Fast Refresh | `dmotion dev`: reloads on save, keeps the playhead |
| Alpha output | ProRes 4444, VP8/VP9 | ProRes 4444, VP9, PNG, GIF |
| Licensing | Remotion license; company license for larger teams | Apache-2.0 |

What Remotion has and Dynamic Motion does not have yet:

- **Studio.** A browser-based editor with a visual timeline and a props editor. The preview here is a player window with a scrub bar.
- **`<Player>`.** Embedding a composition in a web page, interactively.
- **Cloud rendering.** Lambda and Cloud Run integrations for rendering at scale.
- **Maturity.** Remotion has years of production use, documentation and a community behind it.

## Roadmap

- [ ] Layout nodes (row/column/stack) so native layers need fewer coordinates
- [ ] Props editor and timeline GUI in the preview
- [ ] Web player (WASM build of the renderer)
- [ ] Native color emoji and bidirectional text (today: use an HTML layer)
- [ ] Native Lottie playback (today it runs in a browser layer) and SVG file import
- [ ] GPU backend for real-time 4K preview
- [ ] Distributed rendering (split frame ranges across machines)

## Architecture

```text
crates/
  dm-core         animation math: interpolate, easing, springs, keyframes, noise, color
  dm-scene        scene graph, builders, FrameCtx, sequences, transitions, compositions,
                  and the JSON wire format other languages use to describe scenes
  dm-assets       local paths, cached downloads, Google Fonts
  dm-audio        decoding, the per-frame-gain mixer, waveform and spectrum analysis
  dm-html         HTML layers: a headless browser driven over the DevTools protocol
  dm-render       tiny-skia rasterizer, text shaping, images, video decode, effects
  dm-export       parallel frame pipeline, FFmpeg encoders, soundtrack
  dm-preview      real-time preview window with live reload
  dm-js           bridge to Node.js workers that evaluate React projects
  dynamic-motion  facade crate: prelude, App CLI, JSON projects, templates
  dm-cli          the `dmotion` binary, including `dev` and `transcribe`
packages/
  react           the `dynamic-motion` npm package: components, hooks, the React renderer, the worker
skills/
  dynamic-motion  the agent skill (SKILL.md and references), shipped inside the npm package
```

**Rendering.** Worker threads pull frame numbers and evaluate the scene function. They rasterize the frame, using offscreen layers only where effects, masks or group opacity need them. A reorder buffer streams frames in order into FFmpeg's stdin, and a bounded in-flight window keeps memory flat for long renders.

**React.** `dmotion` starts Node.js workers that bundle the project with esbuild and mount each composition in a custom React renderer. For every frame the engine asks a worker for the scene; the worker updates the frame context, lets React re-render, and answers with the tree as JSON (`dm_scene::wire`). From there on a React composition is an ordinary composition: preview, export, motion blur and sound work the same.

**Web components.** For projects that use `webComponent()`, the worker builds a second bundle for the browser and a page that hosts it. A web component in the tree becomes an HTML layer pointing at that page; on every frame the page renders the component with react-dom, with the frame and configuration in context, and holds the capture until pending `delayRender` handles are released.

**HTML layers.** One shared headless browser with a pool of tabs. Before each capture the page's virtual clock is set to the frame, animations are paused and scrubbed, and the screenshot is taken with a transparent background. Captures are cached, per frame for animated pages and once for static ones.

## Development

```sh
cd packages/react && npm install && npm run build && npm test && cd ../..
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

The Rust tests that drive Node.js, the browser or FFmpeg skip themselves when those are not installed.

**Releasing.** Set the same version in `Cargo.toml` and `packages/react/package.json`, merge, then push a tag `v<version>`. The release workflow builds `dmotion` for every platform, attaches the files and their checksums to a GitHub release, and publishes the npm package with those checksums inside. No token is stored: npm trusts the workflow itself ([trusted publishing](https://docs.npmjs.com/trusted-publishers)), which is set up once on npmjs.com in the package's settings (GitHub Actions, this repository, workflow `release.yml`, `npm publish` allowed). If the npm step fails, fix the cause and run the workflow again by hand for the same tag (`gh workflow run release.yml -f tag=v<version>`); it publishes the existing release without rebuilding it.

## License

Apache-2.0. See [LICENSE](LICENSE).
