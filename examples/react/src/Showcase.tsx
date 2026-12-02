import {
  Arc,
  Background,
  Circle,
  Easing,
  Group,
  Html,
  Loop,
  Mask,
  Rect,
  Star,
  Text,
  TransitionSeries,
  fade,
  interpolate,
  interpolateColors,
  iris,
  linearGradient,
  linearTiming,
  radialGradient,
  random,
  slide,
  spring,
  springTiming,
  useCurrentFrame,
  useVideoConfig,
  wipe,
} from '@dynamic-motion/react';

const clamp = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const;

/** Four scenes joined by transitions: native vector graphics, text and an HTML layer. */
export function Showcase() {
  return (
    <TransitionSeries>
      <TransitionSeries.Sequence durationInFrames={110}>
        <Title />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={slide({ direction: 'from-right' })} timing={springTiming()} />
      <TransitionSeries.Sequence durationInFrames={150}>
        <Chart />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition
        presentation={wipe({ direction: 'from-left', feather: 40 })}
        timing={linearTiming({ durationInFrames: 24, easing: Easing.inOut(Easing.cubic) })}
      />
      <TransitionSeries.Sequence durationInFrames={170}>
        <WebLayer />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={iris()} timing={linearTiming({ durationInFrames: 28 })} />
      <TransitionSeries.Sequence durationInFrames={110}>
        <Outro />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={fade()} timing={linearTiming({ durationInFrames: 20 })} />
    </TransitionSeries>
  );
}

function Backdrop({ from, to }: { from: string; to: string }) {
  const frame = useCurrentFrame();
  const { width, height } = useVideoConfig();
  return (
    <>
      <Background fill={linearGradient(135, [from, to])} />
      {/* Slow drifting lights, blended additively. */}
      {[0, 1, 2].map((i) => (
        <Circle
          key={i}
          x={width * (0.25 + 0.25 * i) + Math.sin(frame / 50 + i * 2) * 120}
          y={height * (0.35 + 0.15 * i) + Math.cos(frame / 60 + i) * 80}
          radius={420}
          fill={radialGradient(['#ffffff22', '#ffffff00'])}
          blend="screen"
        />
      ))}
    </>
  );
}

function Title() {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  const line = spring({ frame: frame - 24, fps, config: { damping: 200 } });
  return (
    <Group>
      <Backdrop from="#0b1020" to="#1e1b4b" />
      <Text
        x={width / 2}
        y={height / 2 - 30}
        fontSize={150}
        fontWeight={800}
        letterSpacing={6}
        fill={linearGradient(90, ['#e0e7ff', '#a5b4fc', '#67e8f9'])}
        shadow={{ color: '#00000066', y: 12, blur: 30 }}
        glyph={({ index }) => {
          const t = spring({ frame: frame - index * 1.6, fps, config: { damping: 13 } });
          return { y: (1 - t) * 90, opacity: Math.min(1, t * 1.4), rotation: (1 - t) * -12 };
        }}
      >
        DYNAMIC MOTION
      </Text>
      <Rect x={width / 2} y={height / 2 + 80} width={560 * line} height={6} radius={3} fill="#67e8f9" />
      <Text
        x={width / 2}
        y={height / 2 + 140}
        fontSize={40}
        fill="#94a3b8"
        opacity={interpolate(frame, [34, 52], [0, 1], clamp)}
      >
        React components, rendered natively
      </Text>
    </Group>
  );
}

const BARS = [
  { label: 'Mon', value: 0.42 },
  { label: 'Tue', value: 0.66 },
  { label: 'Wed', value: 0.53 },
  { label: 'Thu', value: 0.88 },
  { label: 'Fri', value: 0.74 },
];

function Chart() {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  const base = height * 0.74;
  const progress = interpolate(frame, [20, 110], [0, 0.82], { ...clamp, easing: Easing.out(Easing.cubic) });
  return (
    <Group>
      <Backdrop from="#042f2e" to="#0f172a" />
      <Text x={160} y={150} align="left" fontSize={64} fontWeight={700}>
        Vector graphics
      </Text>
      <Text x={160} y={215} align="left" fontSize={30} fill="#5eead4">
        shapes, gradients, trim paths, masks, blend modes
      </Text>

      {BARS.map((bar, i) => {
        const grow = spring({ frame: frame - 12 - i * 6, fps, config: { damping: 14 } });
        const h = 420 * bar.value * grow;
        return (
          <Group key={bar.label} x={220 + i * 150} y={base}>
            {/* Anchored at the bottom so the bar grows upwards. */}
            <Rect
              width={96}
              height={Math.max(h, 0.01)}
              radius={14}
              anchor="bottom"
              fill={linearGradient(0, ['#0d9488', '#5eead4'])}
              shadow={{ color: '#00000055', y: 10, blur: 24 }}
            />
            <Text y={36} fontSize={26} fill="#99f6e4">
              {bar.label}
            </Text>
            <Text y={-h - 30} fontSize={28} fontWeight={700} opacity={grow}>
              {Math.round(bar.value * 100 * grow)}
            </Text>
          </Group>
        );
      })}

      {/* A progress ring: an arc whose visible part is trimmed. */}
      <Group x={width - 420} y={height / 2 + 30}>
        <Arc radius={170} sweep={360} stroke="#ffffff1f" strokeWidth={26} />
        <Arc
          radius={170}
          sweep={360}
          trimEnd={progress}
          stroke={linearGradient(90, ['#5eead4', '#a5b4fc'])}
          strokeWidth={26}
          glow={{ color: '#5eead4', radius: 18, strength: 1.2 }}
        />
        <Text fontSize={96} fontWeight={800}>
          {`${Math.round(progress * 100)}%`}
        </Text>
        <Loop durationInFrames={90}>
          <Sparkles />
        </Loop>
      </Group>
    </Group>
  );
}

function Sparkles() {
  const frame = useCurrentFrame();
  return (
    <>
      {Array.from({ length: 10 }, (_, i) => {
        const angle = random(`angle-${i}`) * Math.PI * 2;
        const delay = random(`delay-${i}`) * 60;
        const t = interpolate(frame - delay, [0, 30], [0, 1], clamp);
        const distance = 230 + t * 70;
        return (
          <Star
            key={i}
            x={Math.cos(angle) * distance}
            y={Math.sin(angle) * distance}
            points={4}
            outerRadius={14}
            innerRadius={5}
            rotation={frame * 3}
            fill="#fef08a"
            opacity={Math.sin(t * Math.PI)}
            blend="add"
          />
        );
      })}
    </>
  );
}

const CARD_CSS = `
  .stage { height: 100%; display: grid; grid-template-columns: 1fr 1fr; gap: 48px;
           align-items: center; padding: 0 140px; box-sizing: border-box;
           font-family: system-ui, 'Segoe UI', sans-serif; color: #f8fafc; }
  h1 { font-size: 64px; margin: 0 0 12px; letter-spacing: -1px; }
  p { font-size: 30px; line-height: 1.45; color: #cbd5e1; margin: 0; }
  .cards { display: flex; flex-direction: column; gap: 22px; }
  .card { display: flex; align-items: center; gap: 22px; padding: 22px 28px; border-radius: 22px;
          background: linear-gradient(135deg, #ffffff1f, #ffffff0a); border: 1px solid #ffffff2b;
          backdrop-filter: blur(18px); font-size: 30px;
          animation: in 0.7s cubic-bezier(0.22, 1, 0.36, 1) both; }
  .card:nth-child(2) { animation-delay: 0.15s; }
  .card:nth-child(3) { animation-delay: 0.3s; }
  .card b { font-size: 44px; }
  .rtl { direction: rtl; margin-left: auto; color: #fde68a; }
  @keyframes in { from { opacity: 0; transform: translateX(60px) scale(0.96); } }
`;

function WebLayer() {
  const frame = useCurrentFrame();
  const { width, height } = useVideoConfig();
  const accent = interpolateColors(frame, [0, 170], ['#f472b6', '#fb923c']);
  return (
    <Group>
      <Backdrop from="#3b0764" to="#0f172a" />
      {/* Everything inside <Html> is laid out by a real browser engine. */}
      <Html css={CARD_CSS}>
        <div className="stage">
          <div>
            <h1 style={{ color: accent }}>HTML when you want it</h1>
            <p>Flexbox, grid, web fonts, emoji and right-to-left text, composited as one more layer.</p>
          </div>
          <div className="cards">
            <div className="card">
              <b>🎬</b> CSS animations follow the timeline
            </div>
            <div className="card">
              <b>🧩</b> Mix native and web layers freely
              <span className="rtl">خوش آمدید</span>
            </div>
            <div className="card">
              <b>⚡</b> Only this layer uses the browser
            </div>
          </div>
        </div>
      </Html>
      {/* Native nodes on top of the web layer, here revealed through a mask. */}
      <Group>
        <Mask>
          <Rect
            x={width / 2}
            y={height - 70}
            width={interpolate(frame, [40, 90], [0, width], clamp)}
            height={60}
          />
        </Mask>
        <Text x={width / 2} y={height - 70} fontSize={30} fill="#e9d5ff" letterSpacing={6}>
          NATIVE TEXT OVER A WEB LAYER
        </Text>
      </Group>
    </Group>
  );
}

function Outro() {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  const pop = spring({ frame: frame - 6, fps, config: { damping: 10 } });
  return (
    <Group>
      <Backdrop from="#0f172a" to="#312e81" />
      <Group x={width / 2} y={height / 2 - 40} scale={pop}>
        <Circle radius={130} fill={linearGradient(135, ['#6366f1', '#ec4899'])} />
        <Star points={5} outerRadius={72} innerRadius={30} fill="#ffffff" rotation={frame * 1.5} />
      </Group>
      <Text
        x={width / 2}
        y={height / 2 + 170}
        fontSize={54}
        fontWeight={700}
        opacity={interpolate(frame, [20, 40], [0, 1], clamp)}
      >
        Made with Dynamic Motion
      </Text>
    </Group>
  );
}
