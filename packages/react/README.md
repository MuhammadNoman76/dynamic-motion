# @dynamic-motion/react

Write videos in React and TypeScript. Frames are drawn by the native
[Dynamic Motion](https://github.com/MuhammadNoman76/dynamic-motion) engine, not by a browser.

```tsx
import { Background, Composition, Text, registerRoot, spring, useCurrentFrame, useVideoConfig } from '@dynamic-motion/react';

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

The `dmotion` command of this package hands over to the native `dmotion` program, which
needs to be installed once:

```sh
cargo install --git https://github.com/MuhammadNoman76/dynamic-motion dm-cli
```

- Timing and animation work like in Remotion: `Composition`, `Sequence`, `Series`, `Loop`,
  `useCurrentFrame`, `useVideoConfig`, `interpolate`, `spring`, `Easing`, `TransitionSeries`,
  `delayRender`.
- You draw with native nodes (`Group`, `Rect`, `Circle`, `Path`, `Text`, `Image`, `Video`,
  `Audio`) and use `<Html>` for layers that should be laid out by a real browser engine.
- `renderFrame(Component, { frame })` returns the scene tree of a frame for tests.

Full documentation: <https://github.com/MuhammadNoman76/dynamic-motion#react>
