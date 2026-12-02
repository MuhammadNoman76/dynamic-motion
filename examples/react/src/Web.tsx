import {
  AbsoluteFill,
  Background,
  Captions,
  Lottie,
  Sequence,
  Text,
  ThreeCanvas,
  interpolate,
  linearGradient,
  spring,
  useCurrentFrame,
  useVideoConfig,
  webComponent,
  type Caption,
} from '@dynamic-motion/react';

const clamp = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const;

/**
 * A component rendered by a real browser, with react-dom. Hooks, the DOM, CSS and any npm
 * package work here; the result is one layer of the frame.
 */
const Dashboard = webComponent('Dashboard', ({ revenue }: { revenue: number[] }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const max = Math.max(...revenue);
  const total = revenue.reduce((a, b) => a + b, 0);
  const counted = Math.round(total * interpolate(frame, [10, 60], [0, 1], clamp));
  // An SVG line chart drawn on as the frame advances.
  const points = revenue.map((v, i) => `${(i / (revenue.length - 1)) * 520},${200 - (v / max) * 180}`).join(' ');
  const drawn = interpolate(frame, [10, 70], [0, 1], clamp);
  return (
    <AbsoluteFill
      style={{
        padding: 36,
        boxSizing: 'border-box',
        borderRadius: 32,
        background: 'linear-gradient(160deg, #ffffff1f, #ffffff0a)',
        border: '1px solid #ffffff33',
        color: '#f8fafc',
        fontFamily: "system-ui, 'Segoe UI', sans-serif",
        gap: 18,
      }}
    >
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline' }}>
        <span style={{ fontSize: 30, color: '#cbd5e1' }}>Revenue 📈</span>
        <span style={{ fontSize: 56, fontWeight: 800 }}>${counted.toLocaleString('en-US')}</span>
      </div>
      <svg viewBox="-10 0 540 210" style={{ flex: 1, overflow: 'visible' }}>
        <polyline
          points={points}
          fill="none"
          stroke="#67e8f9"
          strokeWidth={8}
          strokeLinecap="round"
          strokeLinejoin="round"
          pathLength={1}
          strokeDasharray={1}
          strokeDashoffset={1 - drawn}
        />
      </svg>
      <div style={{ display: 'grid', gridTemplateColumns: `repeat(${revenue.length}, 1fr)`, gap: 10 }}>
        {revenue.map((v, i) => {
          const grow = spring({ frame: frame - 20 - i * 3, fps, config: { damping: 14 } });
          return (
            <div key={i} style={{ height: 70, display: 'flex', alignItems: 'flex-end' }}>
              <div
                style={{
                  width: '100%',
                  height: `${(v / max) * 100 * grow}%`,
                  borderRadius: 8,
                  background: 'linear-gradient(#a78bfa, #6366f1)',
                }}
              />
            </div>
          );
        })}
      </div>
    </AbsoluteFill>
  );
});

/** A three.js scene, rendered with WebGL in the browser for every frame. */
const Cube = webComponent('Cube', () => (
  <ThreeCanvas
    camera={{ position: [0, 0, 4.2], fov: 45 }}
    onCreate={({ THREE, scene }) => {
      const cube = new THREE.Mesh(
        new THREE.BoxGeometry(1.5, 1.5, 1.5),
        new THREE.MeshStandardMaterial({ color: 0x8b5cf6, roughness: 0.35, metalness: 0.2 }),
      );
      cube.name = 'cube';
      scene.add(cube);
      scene.add(new THREE.AmbientLight(0xffffff, 0.9));
      const light = new THREE.DirectionalLight(0xffffff, 2.4);
      light.position.set(3, 4, 5);
      scene.add(light);
    }}
    onFrame={({ scene, time }) => {
      const cube = scene.getObjectByName('cube');
      cube.rotation.x = time * 0.9;
      cube.rotation.y = time * 1.3;
    }}
  />
));

const WORDS = ['Any', 'React', 'library,', 'Lottie,', 'three.js', 'and', 'captions,', 'all', 'in', 'one', 'frame.'];
const CAPTIONS: Caption[] = WORDS.map((text, i) => ({ text, startMs: 600 + i * 330, endMs: 600 + (i + 1) * 330 }));

/** Native layers, browser-rendered components and ready-made integrations together. */
export function WebShowcase() {
  const { width, height } = useVideoConfig();
  return (
    <>
      <Background fill={linearGradient(135, ['#0b1020', '#1e1b4b'])} />
      <Text x={width / 2} y={110} fontSize={64} fontWeight={800}>
        Web components in a native frame
      </Text>

      <Dashboard
        revenue={[12, 18, 15, 27, 31, 26, 38, 45]}
        layer={{ width: 760, height: 520, x: 470, y: 500, shadow: { y: 24, blur: 60, color: '#00000066' } }}
      />
      <Cube layer={{ width: 520, height: 520, x: 1180, y: 480 }} />
      <Sequence from={15}>
        <Lottie src="pulse.json" loop layer={{ width: 300, height: 300, x: 1640, y: 480 }} />
      </Sequence>

      <Captions
        captions={CAPTIONS}
        combineWithinMs={1700}
        x={width / 2}
        y={height - 130}
        fontSize={60}
        highlightColor="#facc15"
        highlightScale={1.12}
        stroke="#020617"
        strokeWidth={10}
      />
    </>
  );
}

/** The same kind of component as a whole composition: everything is drawn by the browser. */
export function BrowserOnly({ title }: { title: string }) {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const pop = spring({ frame, fps, config: { damping: 12 } });
  return (
    <AbsoluteFill
      style={{
        background: 'linear-gradient(135deg, #0f172a, #7c3aed)',
        alignItems: 'center',
        justifyContent: 'center',
        fontFamily: "system-ui, 'Segoe UI', sans-serif",
        color: 'white',
      }}
    >
      <h1 style={{ fontSize: 110, margin: 0, transform: `scale(${pop})` }}>{title}</h1>
      <p style={{ fontSize: 36, opacity: interpolate(frame, [15, 35], [0, 0.8], clamp) }}>
        a whole composition rendered by the browser
      </p>
    </AbsoluteFill>
  );
}
