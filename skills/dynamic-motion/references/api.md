# Dynamic Motion API reference

Everything is imported from `'dynamic-motion'`.

## Contents

- [Compositions](#compositions)
- [Hooks](#hooks)
- [Time](#time)
- [Animation functions](#animation-functions)
- [Props every node takes](#props-every-node-takes)
- [Shapes](#shapes)
- [Text](#text)
- [Images, video, sound](#images-video-sound)
- [Groups and masks](#groups-and-masks)
- [Transitions](#transitions)
- [HTML layers](#html-layers)
- [Web components](#web-components)
- [Lottie, Rive, three.js](#lottie-rive-threejs)
- [Captions](#captions)
- [Fonts, assets, data loading](#fonts-assets-data-loading)

## Compositions

```tsx
registerRoot(() => (
  <>
    <Composition id="Main" component={Main} width={1920} height={1080} fps={30}
                 durationInFrames={300} defaultProps={{ title: 'Hi' }} />
    <Still id="Thumb" component={Thumb} width={1280} height={720} />
  </>
));
```

`<Composition>` props:

| Prop | Meaning |
|------|---------|
| `id` | Name used on the command line. Letters, digits, `-`, `_`. |
| `component` | The React component. It receives the props. |
| `width`, `height` | Pixels. Common: 1920×1080 (landscape), 1080×1920 (vertical), 1080×1080 (square). |
| `fps`, `durationInFrames` | Frame rate and length. |
| `defaultProps` | Props used unless `--props` overrides them. |
| `calculateMetadata` | `({ props }) => ({ durationInFrames?, width?, height?, fps?, props? })`, may be async. Use it to make the video as long as its data. |
| `backgroundColor` | Color behind everything. Default black. |
| `renderer` | `'native'` (default) or `'browser'` (the whole component is HTML rendered by a browser). |

`<Still>` is a one-frame composition. `<Folder>` only groups compositions.

## Hooks

- `useCurrentFrame(): number` - current frame, starting at 0; restarts inside `<Sequence>`.
  Can be fractional when motion blur is on, so do not use it as an array index without
  `Math.floor`.
- `useVideoConfig()` - `{ id, width, height, fps, durationInFrames, props }`. Inside a
  `<Sequence>`, `durationInFrames` is the sequence's length.
- `useCurrentTime(): number` - seconds.

## Time

| Component | Props | Effect |
|-----------|-------|--------|
| `<Sequence>` | `from` (default 0), `durationInFrames` | Children are shown in that range and see frame 0 at `from`. |
| `<Series>` + `<Series.Sequence>` | `durationInFrames`, `offset` | Items play one after another. |
| `<Loop>` | `durationInFrames`, `times` | Repeats children. |
| `<Freeze>` | `frame` | Children see a fixed frame. |
| `<Speed>` | `rate` | Children's time runs faster or slower (sound follows). |

## Animation functions

```ts
interpolate(input, inputRange, outputRange, { easing?, extrapolateLeft?, extrapolateRight? })
// extrapolate: 'extend' (default) | 'clamp' | 'identity' | 'wrap'
clampedInterpolate(input, inputRange, outputRange, easing?)   // clamped on both sides

spring({ frame, fps, config?, from = 0, to = 1, delay?, durationInFrames?, reverse? })
// config: { damping = 10, mass = 1, stiffness = 100, overshootClamping = false }
// damping 200 = smooth, no bounce; damping 8-12 = bouncy
measureSpring({ fps, config? })            // frames until the spring rests

Easing.linear, Easing.ease, Easing.quad, Easing.cubic, Easing.sin, Easing.circle, Easing.exp,
Easing.bounce, Easing.poly(n), Easing.back(s), Easing.elastic(b), Easing.bezier(x1, y1, x2, y2),
Easing.in(e), Easing.out(e), Easing.inOut(e)

interpolateColors(input, inputRange, colors, { space?: 'srgb' | 'oklab' })   // returns '#rrggbb'
withAlpha('#6366f1', 0.5)                  // '#6366f180'
random('seed')                             // stable number in [0, 1)
randomRange('seed', min, max)
noise2D('seed', x, y), noise3D('seed', x, y, z)   // smooth values in about [-1, 1]
```

Multi-step example: `interpolate(frame, [0, 20, 70, 90], [0, 1, 1, 0], clamp)` fades in,
holds, fades out.

## Props every node takes

| Prop | Meaning |
|------|---------|
| `x`, `y` | Position of the node's anchor in its parent, in pixels. |
| `scale`, `scaleX`, `scaleY` | `scale` is a number or `[x, y]`. |
| `rotation` | Degrees, clockwise. |
| `skewX`, `skewY` | Degrees. |
| `anchor` | Point of the node that sits at `x, y` and that it rotates and scales around: `'center'` (default for shapes, text, media), `'top-left'`, `'top'`, `'bottom'`, `'left'`, `'right'`, …, or `[0..1, 0..1]`. |
| `pivot` | Like `anchor`, as an absolute point `[x, y]` in the node's own coordinates. Useful on groups. |
| `opacity` | 0 to 1. |
| `blend` | `'normal'`, `'multiply'`, `'screen'`, `'overlay'`, `'add'`, `'darken'`, `'lighten'`, `'softLight'`, `'hardLight'`, `'difference'`, … |
| `visible` | `false` removes the node. |
| `blur` | Gaussian blur radius in pixels. |
| `shadow` | `{ color?, x?, y?, blur? }` or an array of them. |
| `glow` | `{ color, radius, strength? }`. |
| `brightness`, `contrast`, `saturate` | Multipliers, 1 = unchanged. |
| `hueRotate` | Degrees. |
| `grayscale`, `invert` | 0 to 1. |

## Shapes

All shapes are centred on their position and take the paint props below.

| Component | Props |
|-----------|-------|
| `<Rect>` | `width`, `height`, `radius` (corners) |
| `<Circle>` | `radius` |
| `<Ellipse>` | `width`, `height` |
| `<Line>` | `x1`, `y1`, `x2`, `y2` (stroked white, 4px by default) |
| `<Polygon>`, `<Polyline>` | `points: [x, y][]` |
| `<RegularPolygon>` | `sides`, `radius` |
| `<Star>` | `points` (tips, default 5), `outerRadius`, `innerRadius` |
| `<Arc>` | `radius`, `startAngle` (0 = top, clockwise), `sweep` (degrees); stroked by default |
| `<Path>` | `d` (SVG path data) |
| `<Background>` | `fill`; a rectangle covering the frame |

Paint props (shapes and text):

| Prop | Meaning |
|------|---------|
| `fill` | Color string or gradient; `null` or `'none'` for no fill. Shapes default to white. |
| `stroke`, `strokeWidth` | Outline color/gradient and width. |
| `lineCap`, `lineJoin`, `miterLimit` | `'butt' \| 'round' \| 'square'`, `'miter' \| 'round' \| 'bevel'`. |
| `dash`, `dashOffset` | Dash pattern `[on, off, …]`. |
| `trimStart`, `trimEnd`, `trimOffset` | Draw only part of the outline (0 to 1). Animate `trimEnd` from 0 to 1 to draw a line on. |

Gradients:

```ts
linearGradient(angle, colors)               // CSS angles: 90 = left to right, 180 = top to bottom
linearGradient(90, [[0, '#f00'], [0.3, '#ff0'], [1, '#00f']])   // with positions
linearGradientBetween([0, 0], [1, 1], colors)   // points in the shape's box
radialGradient(colors, { center?: [0.5, 0.5], radius?: 0.5 })
sweepGradient(colors, { center?, angle? })
```

Colors are CSS-like strings: `'#rgb'`, `'#rrggbb'`, `'#rrggbbaa'`, `'rgb(…)'`, `'hsl(…)'`,
common names. Use the 8-digit hex form for transparency.

## Text

```tsx
<Text x={960} y={540} fontFamily="Inter" fontSize={96} fontWeight={800} italic
      align="center" lineHeight={1.2} letterSpacing={2} maxWidth={1400} fill="#fff">
  Line one{'\n'}line two
</Text>
```

| Prop | Meaning |
|------|---------|
| `text` or children | The text. `\n` breaks lines. |
| `fontFamily` | A family or a list of fallbacks. |
| `fontSize` | Pixels, default 64. |
| `fontWeight` | 100 to 900, or `'bold'`. |
| `align` | `'left' \| 'center' \| 'right'`. Also anchors the block on that edge. |
| `maxWidth` | Wrap lines at this width. |
| `lineHeight`, `letterSpacing` | Multiple of the font size; pixels. |
| `reveal` | Typewriter: show only the first N characters (fractions fade the next one in). |
| `glyph` | `({ index, count, word, line, char }) => ({ x?, y?, scale?, rotation?, opacity?, color? })`: animate each character. |

Text is white by default. To measure nothing is needed for centring: text is centred on
`x, y` unless `align` or `anchor` says otherwise.

## Images, video, sound

```tsx
<Image src={staticFile('logo.png')} x={960} y={540} width={400} radius={24} />
<Video src="clip.mp4" x={960} y={540} width={1920} height={1080} fit="cover"
       startFrom={30} volume={0.5} playbackRate={1} />
<Audio src="music.mp3" volume={(f) => interpolate(f, [0, 30], [0, 1], clamp)} />
```

- `width` / `height`: give one to keep the aspect ratio, both for a box filled according to
  `fit` (`'contain'`, `'cover'`, `'fill'`). `radius` rounds the corners.
- `<Video>` and `<Audio>`: `startFrom` and `endAt` are frames of the source,
  `playbackRate`, `muted`, and `volume` as a number or a function of the frame (counted
  from when the media started). A video's own soundtrack is included unless `muted`.
- Place media in a `<Sequence>` to choose when it starts.

## Groups and masks

```tsx
<Group x={960} y={540} rotation={10} scale={1.2} opacity={0.9}>
  <Rect width={400} height={200} fill="#6366f1" />     {/* at the group's origin */}
  <Text y={0} fontSize={48}>Label</Text>
</Group>

<Group>
  <Mask><Circle x={960} y={540} radius={300} /></Mask>   {/* direct child of the group */}
  <Image src="photo.jpg" x={960} y={540} width={1920} />
</Group>
```

A group's effects (`opacity`, `blur`, `shadow`, …) apply to its children together.
`<Mask mode>`: `'alpha'` (default), `'invertedAlpha'`, `'luminance'`, `'invertedLuminance'`.

## Transitions

```tsx
<TransitionSeries>
  <TransitionSeries.Sequence durationInFrames={90}><SceneA /></TransitionSeries.Sequence>
  <TransitionSeries.Transition presentation={slide({ direction: 'from-right' })}
                               timing={springTiming()} />
  <TransitionSeries.Sequence durationInFrames={120}><SceneB /></TransitionSeries.Sequence>
</TransitionSeries>
```

- Presentations: `fade()`, `slide({ direction })`, `cover({ direction })`,
  `wipe({ direction, feather })`, `zoom()`, `iris()`, `blur({ radius })`.
  Directions: `'from-left' | 'from-right' | 'from-top' | 'from-bottom'`.
- Timings: `linearTiming({ durationInFrames, easing? })`,
  `springTiming({ config?, durationInFrames? })` (about 23 frames at 30 fps by default).
- Total length = sum of scene lengths − sum of the transition lengths between scenes.
  A transition placed after the last scene animates it out and does not shorten anything.

## HTML layers

```tsx
<Html css={`.card { display: flex; gap: 24px; font: 600 40px system-ui; color: white; }`}>
  <div className="card"><span>🎬</span><span>Laid out by a browser</span></div>
</Html>
```

Props: `width`, `height` (default: the frame), `css`, `head`, `stylesheets`, `tailwind`,
`src` (a page or URL instead of children), `animated`, `radius`, plus the node props.
Children are plain HTML/SVG elements serialized to markup: no event handlers, no hooks
that need a DOM (use a web component for that). CSS animations follow the timeline.
A layer is transparent where the page is.

## Web components

```tsx
const Chart = webComponent('Chart', ({ values }: { values: number[] }) => {
  const frame = useCurrentFrame();
  return <div style={{ height: '100%' }}>{/* any React DOM code or library */}</div>;
});

<Chart values={[1, 2, 3]} layer={{ width: 900, height: 500, x: 960, y: 600 }} />
```

- Define them at module level with a unique name. Props must be JSON data.
- `layer`: `x`, `y`, `width`, `height` (default: the whole frame) plus the node props, and
  `animated: false` for content that never changes, `silent: true` if it plays no sound.
- Inside, the hooks, `Sequence`, `interpolate`, `spring`, `delayRender`, `<AbsoluteFill>`,
  the native nodes, `<Audio>` and `<Video>` all work.
- `<Composition renderer="browser">` renders a whole composition this way.
- Needs `react-dom` installed. Each frame of such a layer costs a browser capture, so
  prefer native nodes where they are enough.

## Lottie, Rive, three.js

```tsx
<Lottie src="anim.json" loop playbackRate={1} fit="contain" layer={{ width: 600, height: 600 }} />
<Rive src="hero.riv" animation="idle" layer={{ width: 800, height: 600 }} />
<Rive src="car.riv" stateMachine="main" inputs={{ speed: 2 }} triggers={{ jump: [20, 50] }} />

const Scene3D = webComponent('Scene3D', () => (
  <ThreeCanvas camera={{ position: [0, 0, 4], fov: 50 }}
    onCreate={({ THREE, scene }) => { /* build the scene once */ }}
    onFrame={({ scene, time, frame }) => { /* update for this frame */ }} />
));
```

Install what you use: `lottie-web`, `@rive-app/canvas`, `three` (and `react-dom`).

## Captions

```tsx
import captions from './talk.captions.json';        // from: dmotion transcribe talk.mp4

<Captions captions={captions} x={960} y={900} fontSize={64} fontWeight={800}
          highlightColor="#facc15" highlightScale={1.1} stroke="#020617" strokeWidth={10}
          combineWithinMs={1200} />
```

- A caption is `{ text, startMs, endMs }`. `combineWithinMs` controls how many words
  share a line (small = one word at a time).
- `parseSrt(text)`, `parseVtt(text)`, `serializeSrt(captions)`,
  `whisperToCaptions(json)`, `createCaptionPages({ captions, combineWithinMs, maxChars })`,
  `captionAt(pages, timeMs)`, `useCaption(pages)` for custom caption designs.

## Fonts, assets, data loading

```ts
loadGoogleFont('Inter', { weights: [400, 800] });   // module level
loadFont('fonts/Brand.ttf');                        // a font file or URL
staticFile('logo.png');                             // file in the project's public/ folder
getInputProps();                                    // props passed with --props
```

Asynchronous data in a component:

```tsx
const [data, setData] = useState(null);
const [handle] = useState(() => delayRender('loading data'));
useEffect(() => {
  fetch(url).then((r) => r.json()).then((d) => { setData(d); continueRender(handle); });
}, []);
```

Prefer `calculateMetadata` on the composition when the data also decides the duration.
For tests, `renderFrame(Component, { frame, props })` returns the scene tree of a frame.
