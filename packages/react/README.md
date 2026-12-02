# dynamic-motion

```sh
npm install dynamic-motion react
```

Write videos in React and TypeScript. Frames are drawn by the native
[Dynamic Motion](https://github.com/MuhammadNoman76/dynamic-motion) engine, not by a browser.

```tsx
import { Background, Composition, Text, registerRoot, spring, useCurrentFrame, useVideoConfig } from 'dynamic-motion';

function Hello({ title }: { title: string }) {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  return (
    <>
      <Background fill="#0f172a" />
      <Text x={width / 2} y={height / 2} fontSize={120} fontWeight={800} scale={spring({ frame, fps })}>
        {title}
      </Text>
    </>
  );
}

registerRoot(() => (
  <Composition id="Hello" component={Hello} width={1920} height={1080} fps={30}
               durationInFrames={90} defaultProps={{ title: 'Hello, world' }} />
));
```

```sh
npx dmotion dev src/index.tsx                       # live preview with hot reload
npx dmotion render src/index.tsx -o out/hello.mp4   # export
```

The `dmotion` command of this package downloads the renderer built for your platform the
first time it runs (Windows x64, Linux x64, macOS), verifies its checksum and keeps it in
your user cache. No Rust toolchain is needed. FFmpeg has to be on your `PATH` for video
export; a locally installed Chrome, Chromium or Edge is used for HTML layers.

- Timing and animation work like in Remotion: `Composition`, `Sequence`, `Series`, `Loop`,
  `useCurrentFrame`, `useVideoConfig`, `interpolate`, `spring`, `Easing`, `TransitionSeries`,
  `delayRender`.
- You draw with native nodes (`Group`, `Rect`, `Circle`, `Path`, `Text`, `Image`, `Video`,
  `Audio`) and use `<Html>` for layers that should be laid out by a real browser engine.
- `webComponent()` renders a component with react-dom in a real browser, as a layer or
  as the whole composition (`renderer="browser"`), so any React library works. Native
  nodes, `<Audio>` and `<Video>` work inside too.
- `<Lottie>`, `<Rive>` and `<ThreeCanvas>` are built in (install `lottie-web`,
  `@rive-app/canvas` or `three`), and so are `<Captions>` with SRT, WebVTT and Whisper
  transcript import.
- `renderFrame(Component, { frame })` returns the scene tree of a frame for tests.
- An agent skill is included: `npx dmotion skill install` copies it to
  `.claude/skills/dynamic-motion`, so coding agents know how to make videos with this
  package.

Full documentation: <https://github.com/MuhammadNoman76/dynamic-motion#react>
