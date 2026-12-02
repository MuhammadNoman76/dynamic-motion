---
name: dynamic-motion
description: Create and render videos from code with Dynamic Motion (the `dynamic-motion` npm package) - React/TypeScript compositions drawn by a fast native engine and exported to MP4, WebM, GIF, ProRes or PNG. Use when asked to make, edit or render a video, animation, motion graphic, intro, promo, explainer, lower third, animated chart, captioned clip, social video or GIF programmatically, or when the project uses dynamic-motion, the dmotion command, or Remotion-style React video code.
---

# Dynamic Motion

Dynamic Motion turns React components into video. A composition is a component that
describes one frame; `useCurrentFrame()` tells it which one. A native engine draws the
frames (no browser), so rendering is fast. A browser is used only for the parts you
explicitly make HTML.

The API mirrors Remotion's for timing and animation (`Composition`, `Sequence`,
`interpolate`, `spring`), but you draw with **native nodes positioned by coordinates**
(`<Rect>`, `<Text>`, `<Image>`), not with `<div>` and CSS.

## Workflow

1. **Check the tools.** Node.js 18+ is required. FFmpeg must be on PATH to export video
   (stills and PNG sequences work without it). Chrome, Chromium or Edge is needed only for
   `<Html>` layers and web components.
2. **Get a project.** New: `npx dynamic-motion new my-video --react`, then `npm install`.
   Existing: `npm install dynamic-motion react`. No Rust toolchain is needed; the `dmotion`
   command downloads the renderer on first use.
3. **Write the composition** (see below). Keep every visual value a function of the frame.
4. **Look at your work before rendering the video.** Render stills at a few key frames
   and open the images:
   `npx dmotion still src/index.tsx <Id> --frame 45 -o out/f45.png`
   Check layout, overlaps, text that runs off the frame, and timing. Fix and repeat.
5. **Render.** `npx dmotion render src/index.tsx <Id> -o out/video.mp4`
6. **Report** the output path, resolution, duration, and anything you could not verify.

## Minimal project

`src/index.tsx` is the entry file. It registers one or more compositions:

```tsx
import { Background, Composition, Sequence, Text, interpolate, linearGradient,
         registerRoot, spring, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

function Intro({ title }: { title: string }) {
  const frame = useCurrentFrame();
  const { width, height, fps, durationInFrames } = useVideoConfig();
  const pop = spring({ frame, fps, config: { damping: 12 } });
  const fadeOut = interpolate(frame, [durationInFrames - 15, durationInFrames - 1], [1, 0], {
    extrapolateLeft: 'clamp', extrapolateRight: 'clamp',
  });
  return (
    <>
      <Background fill={linearGradient(135, ['#0f172a', '#312e81'])} />
      <Text x={width / 2} y={height / 2} fontSize={120} fontWeight={800} scale={pop} opacity={fadeOut}>
        {title}
      </Text>
      <Sequence from={20}>
        <Text x={width / 2} y={height / 2 + 110} fontSize={36} fill="#c7d2fe">
          made with code
        </Text>
      </Sequence>
    </>
  );
}

registerRoot(() => (
  <Composition id="Intro" component={Intro} width={1920} height={1080} fps={30}
               durationInFrames={90} defaultProps={{ title: 'Hello' }} />
));
```

## Rules that prevent the usual mistakes

- **Everything comes from the frame.** Derive positions, opacity and text from
  `useCurrentFrame()`. Never use timers, `Date`, `Math.random()` or CSS transitions in
  native nodes. For randomness use `random('seed')`, which is stable across frames.
- **Coordinates are pixels from the top-left of the frame.** Shapes, text, images and
  video are *centred* on their `x, y`. Children of a `<Group>` are positioned relative to
  the group's `x, y`. Use `anchor="top-left"` (or `[0, 0]`) when you want a corner at `x, y`.
- **Always give `<Text>` an `x` and `y`.** There is no automatic layout: without them the
  text sits at the top-left corner. Centre with `x={width / 2}`. For left-aligned text use
  `align="left"`, which also anchors it on its left edge.
- **`interpolate` keeps going outside its range.** Pass
  `{ extrapolateLeft: 'clamp', extrapolateRight: 'clamp' }` for fades and moves, or use
  `clampedInterpolate`.
- **Times are frames.** Convert seconds with `seconds * fps`. Inside `<Sequence from={n}>`
  the frame starts again at 0.
- **Native nodes take no `style` or `className`.** HTML and CSS only work inside `<Html>`
  or a component made with `webComponent()`.
- **One `<Text>` has one style.** For mixed styles use several `<Text>` nodes, or the
  `glyph` callback to style characters individually.
- **`durationInFrames` must cover the content.** A `TransitionSeries` is shorter than the
  sum of its scenes: each transition overlaps two scenes.
- **Assets**: a `src` is a path relative to the entry file, an imported file, a file in
  `public/` via `staticFile('name')`, or an `https://` URL.
- **Fonts**: call `loadGoogleFont('Inter', { weights: [400, 800] })` at module level, then
  use `fontFamily="Inter"`. Without it, text uses a system sans-serif.
- **`react-dom` is only needed for browser-rendered parts** (`webComponent`, `<Lottie>`,
  `<Rive>`, `renderer="browser"`). Install it when the renderer asks for it.

## Core API at a glance

| Need | Use |
|------|-----|
| Frame and video info | `useCurrentFrame()`, `useVideoConfig()` → `{ width, height, fps, durationInFrames }` |
| Show something for a while | `<Sequence from={30} durationInFrames={60}>` |
| One thing after another | `<Series><Series.Sequence durationInFrames={60}>…` |
| Scenes with transitions | `<TransitionSeries>` with `fade()`, `slide()`, `wipe()`, `zoom()`, `iris()`, `blur()` |
| Repeat / hold / change speed | `<Loop durationInFrames={30}>`, `<Freeze frame={10}>`, `<Speed rate={2}>` |
| Animate a number | `interpolate(frame, [0, 30], [0, 1], clamp)`, `spring({ frame, fps })`, `Easing.*` |
| Animate a color | `interpolateColors(frame, [0, 60], ['#f00', '#00f'])` |
| Shapes | `<Rect>`, `<Circle>`, `<Ellipse>`, `<Line>`, `<Polygon>`, `<Star>`, `<Arc>`, `<Path d>` |
| Text | `<Text fontSize fontWeight fontFamily align maxWidth>`; per-letter animation with `glyph` |
| Pictures and clips | `<Image src>`, `<Video src>` (plays its own sound), `<Audio src volume>` |
| Grouping, masking | `<Group x y rotation scale opacity>`, `<Mask>` as a child of a group |
| Fills | a color string, `linearGradient(angle, colors)`, `radialGradient(colors)` |
| Effects (any node) | `opacity`, `blur`, `shadow`, `glow`, `blend`, `brightness`, `saturate`, … |
| Full-frame background | `<Background fill>` |
| CSS layout, emoji, web fonts | `<Html css="…">…HTML children…</Html>` |
| Any React/DOM library | `webComponent('Name', Component)`, or `<Composition renderer="browser">` |
| Lottie, Rive, three.js | `<Lottie src>`, `<Rive src>`, `<ThreeCanvas>` |
| Subtitles | `<Captions captions>`; get captions with `dmotion transcribe file.mp4` |

Full props and signatures: [references/api.md](references/api.md).
Ready-made patterns (titles, lower thirds, charts, captions, transitions, HTML layers):
[references/recipes.md](references/recipes.md).
Commands, export options and troubleshooting: [references/cli.md](references/cli.md).

## Commands

```sh
npx dmotion list   src/index.tsx                      # compositions in the project
npx dmotion still  src/index.tsx Intro --frame 45 -o out/f45.png
npx dmotion render src/index.tsx Intro -o out/intro.mp4
npx dmotion render src/index.tsx Intro -o out/intro.gif --scale 0.5
npx dmotion render src/index.tsx Intro --props '{"title": "Launch day"}' -o out/launch.mp4
npx dmotion dev    src/index.tsx Intro                # preview window; needs a display
```

When working without a display (as an agent usually does), do not use `dev`; use `still`
to look at frames.

## Verifying your work

- Render stills at the start, the middle of each scene, each transition, and the last
  frame. Read the image files and check them. A still takes well under a second for
  native compositions.
- `--scale 0.5` renders at half size for quick checks; use full size for the final video.
- `--frames 0-59` renders only part of the video.
- If a component throws, the render fails with the message and a stack line; nothing is
  written. Fix the error rather than catching it.
- After the final render, confirm the file exists and state its length
  (`durationInFrames / fps` seconds).
