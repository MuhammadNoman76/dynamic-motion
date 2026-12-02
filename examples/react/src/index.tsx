import { Composition, registerRoot } from '@dynamic-motion/react';
import { Hello } from './Hello';
import { Showcase } from './Showcase';

// Every <Composition> is a video you can preview and render:
//   dmotion dev examples/react/src/index.tsx Showcase
//   dmotion render examples/react/src/index.tsx Hello --props '{"title": "Hi there"}'
function Root() {
  return (
    <>
      <Composition
        id="Showcase"
        component={Showcase}
        width={1920}
        height={1080}
        fps={30}
        // 540 frames of scenes minus the 75 frames the three transitions overlap.
        durationInFrames={465}
      />
      <Composition
        id="Hello"
        component={Hello}
        width={1280}
        height={720}
        fps={60}
        durationInFrames={150}
        defaultProps={{ title: 'Hello, world', accent: '#818cf8' }}
      />
    </>
  );
}

registerRoot(Root);
