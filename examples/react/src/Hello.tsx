import {
  Background,
  Circle,
  Group,
  Sequence,
  Text,
  interpolate,
  linearGradient,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from '@dynamic-motion/react';

export interface HelloProps extends Record<string, unknown> {
  title: string;
  accent: string;
}

/** The smallest useful video: a springy title over a gradient. */
export function Hello({ title, accent }: HelloProps) {
  const frame = useCurrentFrame();
  const { width, height, fps, durationInFrames } = useVideoConfig();
  const pop = spring({ frame, fps, delay: 8, config: { damping: 9 } });
  const fadeOut = interpolate(frame, [durationInFrames - 20, durationInFrames - 1], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <Group opacity={fadeOut}>
      <Background fill={linearGradient(135, ['#0f172a', '#312e81'])} />
      <Circle
        x={width / 2}
        y={height / 2}
        radius={260 * pop}
        fill={accent}
        opacity={0.25}
        blur={40}
      />
      <Text
        x={width / 2}
        y={height / 2}
        fontSize={120}
        fontWeight={800}
        scale={pop}
        // Every letter rises on its own, a few frames apart.
        glyph={({ index }) => {
          const t = interpolate(frame - index * 2, [10, 24], [0, 1], {
            extrapolateLeft: 'clamp',
            extrapolateRight: 'clamp',
          });
          return { y: (1 - t) * 60, opacity: t };
        }}
      >
        {title}
      </Text>
      <Sequence from={40}>
        <Subtitle />
      </Sequence>
    </Group>
  );
}

function Subtitle() {
  const frame = useCurrentFrame();
  const { width, height } = useVideoConfig();
  return (
    <Text
      x={width / 2}
      y={height / 2 + 120}
      fontSize={36}
      fill="#c7d2fe"
      opacity={interpolate(frame, [0, 15], [0, 1], { extrapolateRight: 'clamp' })}
    >
      written in React, rendered natively
    </Text>
  );
}
