# Dynamic Motion recipes

Complete components you can copy and adapt. Each one is rendered as part of the project's
checks, so it works as written. The first comment line gives the composition it was
checked with: `width x height`, frame rate and length in frames.

Register a recipe like any component:

```tsx
<Composition id="StaggeredTitle" component={StaggeredTitle} width={1920} height={1080} fps={30} durationInFrames={90} />
```

## Contents

- [Title with letters that rise one by one](#title-with-letters-that-rise-one-by-one)
- [Lower third](#lower-third)
- [Animated bar chart](#animated-bar-chart)
- [Progress ring](#progress-ring)
- [Scenes joined by transitions](#scenes-joined-by-transitions)
- [Typewriter text](#typewriter-text)
- [Slow push-in on a photo](#slow-push-in-on-a-photo)
- [Captions that follow a voice](#captions-that-follow-a-voice)
- [Music that ducks under a voice](#music-that-ducks-under-a-voice)
- [Cards laid out with CSS](#cards-laid-out-with-css)
- [A component rendered by the browser](#a-component-rendered-by-the-browser)

## Title with letters that rise one by one

`glyph` styles every character separately; the text is still shaped as one line.

```tsx
// recipe: StaggeredTitle 1920x1080 30fps 90f
import { Background, Rect, Text, interpolate, linearGradient, spring, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

const clamp = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const;

export function StaggeredTitle() {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  const line = spring({ frame: frame - 18, fps, config: { damping: 200 } });
  return (
    <>
      <Background fill={linearGradient(135, ['#0b1020', '#1e1b4b'])} />
      <Text
        x={width / 2}
        y={height / 2 - 30}
        fontSize={140}
        fontWeight={800}
        letterSpacing={4}
        glyph={({ index }) => {
          const t = spring({ frame: frame - index * 2, fps, config: { damping: 14 } });
          return { y: (1 - t) * 80, opacity: Math.min(1, t * 1.5) };
        }}
      >
        BIG TITLE
      </Text>
      <Rect x={width / 2} y={height / 2 + 70} width={480 * line} height={6} radius={3} fill="#67e8f9" />
      <Text x={width / 2} y={height / 2 + 130} fontSize={40} fill="#94a3b8" opacity={interpolate(frame, [30, 45], [0, 1], clamp)}>
        a subtitle that fades in
      </Text>
    </>
  );
}
```

## Lower third

Slides in, holds, slides out. Render with `--transparent --codec prores4444` (or
`-o lower.webm`) to overlay it on footage in an editor.

```tsx
// recipe: LowerThird 1920x1080 30fps 150f
import { Group, Rect, Text, spring, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

export function LowerThird({ name = 'Ayesha Khan', role = 'Product Designer' }) {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const enter = spring({ frame, fps, config: { damping: 200 } });
  const exit = spring({ frame: frame - (durationInFrames - 25), fps, config: { damping: 200 } });
  const offset = (1 - enter + exit) * -760;
  return (
    <Group x={120 + offset} y={860}>
      <Rect width={620} height={130} radius={16} anchor="top-left" fill="#0f172ae6" />
      <Rect width={10} height={130} radius={5} anchor="top-left" fill="#22d3ee" />
      <Text x={40} y={45} align="left" fontSize={44} fontWeight={700}>
        {name}
      </Text>
      <Text x={40} y={95} align="left" fontSize={28} fill="#94a3b8">
        {role}
      </Text>
    </Group>
  );
}
```

## Animated bar chart

Bars are anchored at the bottom so they grow upwards. Each `<Group>` is one column.

```tsx
// recipe: BarChart 1920x1080 30fps 120f
import { Background, Group, Rect, Text, linearGradient, spring, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

const DATA = [
  { label: 'Q1', value: 42 },
  { label: 'Q2', value: 58 },
  { label: 'Q3', value: 51 },
  { label: 'Q4', value: 83 },
];

export function BarChart() {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  const max = Math.max(...DATA.map((d) => d.value));
  const chartHeight = 520;
  const base = height - 220;
  const step = 240;
  const left = (width - step * (DATA.length - 1)) / 2;
  return (
    <>
      <Background fill="#0f172a" />
      <Text x={width / 2} y={130} fontSize={64} fontWeight={700}>
        Revenue by quarter
      </Text>
      {DATA.map((d, i) => {
        const grow = spring({ frame: frame - 10 - i * 6, fps, config: { damping: 14 } });
        const barHeight = (d.value / max) * chartHeight * grow;
        const shown = Math.min(1, grow);
        return (
          <Group key={d.label} x={left + i * step} y={base}>
            <Rect width={130} height={Math.max(barHeight, 0.01)} radius={12} anchor="bottom" fill={linearGradient(0, ['#4f46e5', '#22d3ee'])} />
            <Text y={48} fontSize={32} fill="#94a3b8">
              {d.label}
            </Text>
            <Text y={-barHeight - 36} fontSize={36} fontWeight={700} opacity={shown}>
              {String(Math.round(d.value * shown))}
            </Text>
          </Group>
        );
      })}
    </>
  );
}
```

## Progress ring

An `<Arc>` drawn twice: a faint full circle and a coloured one trimmed to the progress.

```tsx
// recipe: ProgressRing 1080x1080 30fps 90f
import { Arc, Background, Easing, Text, interpolate, linearGradient, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

export function ProgressRing({ target = 0.76 }) {
  const frame = useCurrentFrame();
  const { width, height } = useVideoConfig();
  const progress = interpolate(frame, [10, 70], [0, target], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: Easing.out(Easing.cubic),
  });
  return (
    <>
      <Background fill="#0f172a" />
      <Arc x={width / 2} y={height / 2} radius={260} sweep={360} stroke="#1e293b" strokeWidth={40} />
      <Arc
        x={width / 2}
        y={height / 2}
        radius={260}
        sweep={360}
        trimEnd={progress}
        stroke={linearGradient(90, ['#22d3ee', '#a78bfa'])}
        strokeWidth={40}
      />
      <Text x={width / 2} y={height / 2} fontSize={150} fontWeight={800}>
        {`${Math.round(progress * 100)}%`}
      </Text>
    </>
  );
}
```

## Scenes joined by transitions

Total length is the sum of the scenes minus the transitions between them:
90 + 90 + 80 − 20 − 24 = 216 frames.

```tsx
// recipe: Scenes 1920x1080 30fps 216f
import { Background, Text, TransitionSeries, linearTiming, slide, useVideoConfig, wipe } from 'dynamic-motion';

function Card({ label, color }: { label: string; color: string }) {
  const { width, height } = useVideoConfig();
  return (
    <>
      <Background fill={color} />
      <Text x={width / 2} y={height / 2} fontSize={140} fontWeight={800}>
        {label}
      </Text>
    </>
  );
}

export function Scenes() {
  return (
    <TransitionSeries>
      <TransitionSeries.Sequence durationInFrames={90}>
        <Card label="One" color="#1d4ed8" />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={slide({ direction: 'from-right' })} timing={linearTiming({ durationInFrames: 20 })} />
      <TransitionSeries.Sequence durationInFrames={90}>
        <Card label="Two" color="#7c3aed" />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={wipe({ direction: 'from-left', feather: 40 })} timing={linearTiming({ durationInFrames: 24 })} />
      <TransitionSeries.Sequence durationInFrames={80}>
        <Card label="Three" color="#be123c" />
      </TransitionSeries.Sequence>
    </TransitionSeries>
  );
}
```

## Typewriter text

`reveal` shows the first N characters; a fractional value fades the next one in.

```tsx
// recipe: Typewriter 1920x1080 30fps 120f
import { Background, Text, interpolate, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

export function Typewriter({ text = 'Typing one letter at a time...' }) {
  const frame = useCurrentFrame();
  const { height } = useVideoConfig();
  const shown = interpolate(frame, [10, 10 + text.length * 2], [0, text.length], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  return (
    <>
      <Background fill="#0a0a0a" />
      <Text x={200} y={height / 2} align="left" fontFamily="monospace" fontSize={64} fill="#22c55e" reveal={shown}>
        {text}
      </Text>
    </>
  );
}
```

## Slow push-in on a photo

Put the picture in the project's `public/` folder. `fit="cover"` fills the frame; the
gradient rectangle keeps the caption readable.

```tsx
// recipe: KenBurns 1920x1080 30fps 150f needs=image
import { Image, Rect, Text, linearGradient, staticFile, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

export function KenBurns() {
  const frame = useCurrentFrame();
  const { width, height, durationInFrames } = useVideoConfig();
  const t = frame / (durationInFrames - 1);
  return (
    <>
      <Image src={staticFile('photo.png')} x={width / 2 - (t - 0.5) * 80} y={height / 2} width={width} height={height} fit="cover" scale={1.08 + t * 0.1} />
      <Rect x={width / 2} y={height - 150} width={width} height={300} fill={linearGradient(180, ['#00000000', '#000000cc'])} />
      <Text x={100} y={height - 120} align="left" fontSize={64} fontWeight={700}>
        A slow push-in on a photo
      </Text>
    </>
  );
}
```

## Captions that follow a voice

Get the captions from a recording with `npx dmotion transcribe voice.wav`, which writes
`voice.captions.json`, and import that file instead of the inline list.

```tsx
// recipe: CaptionedVoice 1080x1920 30fps 120f needs=audio
import { Audio, Background, Captions, linearGradient, staticFile, useVideoConfig } from 'dynamic-motion';

const CAPTIONS = [
  { text: 'These', startMs: 200, endMs: 500 },
  { text: 'words', startMs: 500, endMs: 850 },
  { text: 'light', startMs: 850, endMs: 1150 },
  { text: 'up', startMs: 1150, endMs: 1400 },
  { text: 'as', startMs: 1900, endMs: 2100 },
  { text: 'they', startMs: 2100, endMs: 2350 },
  { text: 'are', startMs: 2350, endMs: 2600 },
  { text: 'spoken.', startMs: 2600, endMs: 3300 },
];

export function CaptionedVoice() {
  const { width, height } = useVideoConfig();
  return (
    <>
      <Background fill={linearGradient(180, ['#111827', '#1e3a8a'])} />
      <Audio src={staticFile('voice.wav')} />
      <Captions
        captions={CAPTIONS}
        x={width / 2}
        y={height * 0.7}
        fontSize={96}
        combineWithinMs={1300}
        highlightColor="#facc15"
        highlightScale={1.1}
        stroke="#020617"
        strokeWidth={14}
      />
    </>
  );
}
```

## Music that ducks under a voice

`volume` can be a function of the frame. Here the music fades in, drops while the voice
plays, and comes back.

```tsx
// recipe: MusicBed 1280x720 30fps 150f needs=audio
import { Audio, Background, Sequence, Text, interpolate, staticFile, useVideoConfig } from 'dynamic-motion';

const clamp = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const;

export function MusicBed() {
  const { width, height } = useVideoConfig();
  return (
    <>
      <Background fill="#111827" />
      <Text x={width / 2} y={height / 2} fontSize={52}>
        Music ducks while the voice plays
      </Text>
      <Audio src={staticFile('music.wav')} volume={(f) => interpolate(f, [0, 15, 45, 60, 110, 125], [0, 0.8, 0.8, 0.2, 0.2, 0.8], clamp)} />
      <Sequence from={55} durationInFrames={60}>
        <Audio src={staticFile('voice.wav')} />
      </Sequence>
    </>
  );
}
```

## Cards laid out with CSS

Inside `<Html>` you write ordinary HTML and CSS. The CSS animation is scrubbed by the
video's timeline, so it renders frame-accurately.

```tsx
// recipe: HtmlCards 1920x1080 30fps 90f needs=browser
import { Background, Html } from 'dynamic-motion';

const CSS = `
  .grid { height: 100%; display: grid; grid-template-columns: repeat(3, 420px); gap: 40px;
          align-content: center; justify-content: center; font-family: system-ui, sans-serif; }
  .card { padding: 36px; border-radius: 28px; color: #e2e8f0; background: #ffffff14;
          border: 1px solid #ffffff33; animation: rise 0.7s cubic-bezier(0.22, 1, 0.36, 1) both; }
  .card h2 { margin: 0 0 12px; font-size: 44px; color: #fff; }
  .card p { margin: 0; font-size: 26px; line-height: 1.4; }
  @keyframes rise { from { opacity: 0; transform: translateY(60px); } }
`;

export function HtmlCards() {
  return (
    <>
      <Background fill="#0f172a" />
      <Html css={CSS}>
        <div className="grid">
          {['Fast', 'Native', 'Yours'].map((label, i) => (
            <div className="card" key={label} style={{ animationDelay: `${i * 0.12}s` }}>
              <h2>{label}</h2>
              <p>Laid out with CSS grid, animated with CSS keyframes.</p>
            </div>
          ))}
        </div>
      </Html>
    </>
  );
}
```

## A component rendered by the browser

`webComponent()` is for anything that needs a real DOM: a charting library, a canvas, or,
as here, a CSS feature the native nodes do not have. It needs `react-dom` in the project.
Pass data as props; `layer` places the result in the frame.

```tsx
// recipe: WebGauge 1280x720 30fps 60f needs=browser
import { Background, Text, interpolate, useCurrentFrame, webComponent } from 'dynamic-motion';

const Gauge = webComponent('Gauge', ({ percent }: { percent: number }) => {
  const frame = useCurrentFrame();
  const shown = interpolate(frame, [5, 45], [0, percent], { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' });
  return (
    <div
      style={{
        width: '100%',
        height: '100%',
        borderRadius: '50%',
        display: 'grid',
        placeItems: 'center',
        background: `conic-gradient(#22d3ee ${shown * 3.6}deg, #1e293b 0deg)`,
      }}
    >
      <div
        style={{
          width: '78%',
          height: '78%',
          borderRadius: '50%',
          background: '#0f172a',
          display: 'grid',
          placeItems: 'center',
          color: 'white',
          font: '800 96px system-ui, sans-serif',
        }}
      >
        {Math.round(shown)}%
      </div>
    </div>
  );
});

export function WebGauge() {
  return (
    <>
      <Background fill="#0f172a" />
      <Gauge percent={72} layer={{ width: 420, height: 420, x: 640, y: 320, silent: true }} />
      <Text x={640} y={620} fontSize={40} fill="#94a3b8">
        drawn by the browser, placed in a native frame
      </Text>
    </>
  );
}
```
