import assert from 'node:assert/strict';
import { test } from 'node:test';
import { useEffect, useState } from 'react';
import {
  Audio,
  Background,
  Circle,
  Freeze,
  Group,
  Html,
  Image,
  Loop,
  Mask,
  Rect,
  Sequence,
  Series,
  Speed,
  Text,
  TransitionSeries,
  Video,
  continueRender,
  delayRender,
  fade,
  linearGradient,
  linearTiming,
  renderFrame,
  slide,
  useCurrentFrame,
  useVideoConfig,
  wipe,
  type WireNode,
} from '../src/index.js';

const at = (component: () => unknown, frame: number, extra: Record<string, unknown> = {}) =>
  renderFrame(component as never, { frame, width: 1000, height: 500, fps: 30, durationInFrames: 100, ...extra });

/** The frame number a marker `<Rect width={frame}>` reports. */
const Marker = ({ id = 1 }: { id?: number }) => <Rect width={useCurrentFrame()} height={id} />;
const kids = (n: WireNode) => n.children ?? [];

test('nodes serialize with transform, paint and effects', async () => {
  const scene = await at(
    () => (
      <Group x={10} y={20} rotation={45} opacity={0.5} blend="screen">
        <Rect
          width={100}
          height={50}
          radius={8}
          fill={linearGradient(90, ['#f00', '#00f'])}
          stroke="#fff"
          strokeWidth={4}
          dash={[6, 3]}
          anchor="top-left"
          blur={5}
          shadow={{ y: 4, blur: 10 }}
          saturate={0.5}
        />
        <Circle radius={30} fill={null} stroke="#0f0" visible={false} />
        <Circle radius={30} fill="none" />
      </Group>
    ),
    0,
  );
  const group = kids(scene)[0]!;
  assert.deepEqual(
    { type: group.type, x: group.x, y: group.y, rotation: group.rotation, opacity: group.opacity, blend: group.blend },
    { type: 'group', x: 10, y: 20, rotation: 45, opacity: 0.5, blend: 'screen' },
  );
  const [rect, circle] = kids(group);
  assert.equal(kids(group).length, 2, 'invisible nodes are dropped');
  assert.deepEqual(rect!.fill, { linear: { angle: 90, colors: ['#f00', '#00f'] } });
  assert.deepEqual(rect!.stroke, { paint: '#fff', width: 4, dash: [6, 3] });
  assert.deepEqual(rect!.anchor, [0, 0]);
  assert.deepEqual(rect!.effects, [
    { type: 'adjust', saturation: 0.5 },
    { type: 'blur', radius: 5 },
    { type: 'shadow', color: '#00000080', x: 0, y: 4, blur: 10 },
  ]);
  assert.equal(circle!.fill, null);
});

test('hooks report the frame and configuration', async () => {
  const scene = await at(() => {
    const { width, height, fps, durationInFrames } = useVideoConfig();
    return <Rect width={width} height={height} x={fps} y={durationInFrames} radius={useCurrentFrame()} />;
  }, 12.5);
  assert.deepEqual(kids(scene)[0], { type: 'rect', x: 30, y: 100, width: 1000, height: 500, radius: 12.5 });
  await assert.rejects(renderFrame(() => <Rect width={1} height={1} />, { frame: NaN }));
});

test('Sequence shifts time and hides children outside its range', async () => {
  const Scene = () => (
    <>
      <Sequence from={10} durationInFrames={20}>
        <Marker />
      </Sequence>
      <Sequence from={50}>
        <Sequence from={5}>
          <Marker id={2} />
        </Sequence>
      </Sequence>
    </>
  );
  assert.equal(kids(await at(Scene, 9)).length, 0);
  assert.equal(kids(await at(Scene, 10))[0]!.width, 0);
  assert.equal(kids(await at(Scene, 29))[0]!.width, 19);
  assert.equal(kids(await at(Scene, 30)).length, 0);
  assert.deepEqual(kids(await at(Scene, 60)), [{ type: 'rect', width: 5, height: 2 }]);
  // The scope's duration is what is left of the parent.
  const scene = await at(
    () => (
      <Sequence from={40}>
        <Duration />
      </Sequence>
    ),
    45,
  );
  assert.equal(kids(scene)[0]!.width, 60);
});

const Duration = () => <Rect width={useVideoConfig().durationInFrames} height={1} />;

test('Series, Loop, Freeze and Speed remap time', async () => {
  const Scene = () => (
    <Series>
      <Series.Sequence durationInFrames={10}>
        <Marker id={1} />
      </Series.Sequence>
      <Series.Sequence durationInFrames={10} offset={5}>
        <Marker id={2} />
      </Series.Sequence>
      <Series.Sequence durationInFrames={10}>
        <Marker id={3} />
      </Series.Sequence>
    </Series>
  );
  assert.deepEqual(kids(await at(Scene, 3)), [{ type: 'rect', width: 3, height: 1 }]);
  assert.equal(kids(await at(Scene, 12)).length, 0, 'gap created by the offset');
  assert.deepEqual(kids(await at(Scene, 16)), [{ type: 'rect', width: 1, height: 2 }]);
  assert.deepEqual(kids(await at(Scene, 27)), [{ type: 'rect', width: 2, height: 3 }]);

  const Looped = () => (
    <Loop durationInFrames={8} times={3}>
      <Marker />
    </Loop>
  );
  assert.equal(kids(await at(Looped, 19))[0]!.width, 3);
  assert.equal(kids(await at(Looped, 24)).length, 0);

  const Frozen = () => (
    <Freeze frame={42}>
      <Marker />
    </Freeze>
  );
  assert.equal(kids(await at(Frozen, 7))[0]!.width, 42);

  const Fast = () => (
    <Speed rate={2}>
      <Marker />
    </Speed>
  );
  assert.equal(kids(await at(Fast, 7))[0]!.width, 14);
});

test('Text collects children and animates glyphs', async () => {
  const scene = await at(
    () => (
      <Text
        fontFamily={['Inter', 'Arial']}
        fontSize={80}
        fontWeight="bold"
        align="left"
        maxWidth={400}
        glyph={({ index, count, word, char }) => ({ y: index * 10, opacity: char === 'b' ? 0.5 : 1, scale: count, rotation: word })}
      >
        ab {1 + 1}
        {'\n'}c
      </Text>
    ),
    0,
  );
  const text = kids(scene)[0]!;
  assert.equal(text.text, 'ab 2\nc');
  assert.equal(text.fontWeight, 700);
  assert.deepEqual(text.fontFamily, ['Inter', 'Arial']);
  const glyphs = text.glyphs as { y: number; opacity: number; scale: number; rotation: number }[];
  assert.equal(glyphs.length, 5, 'the line break is not a glyph');
  assert.deepEqual(glyphs.map((g) => g.y), [0, 10, 20, 30, 40]);
  assert.equal(glyphs[1]!.opacity, 0.5);
  assert.deepEqual(glyphs.map((g) => g.rotation), [0, 0, 0, 1, 2], 'word index');
  assert.ok(glyphs.every((g) => g.scale === 5));
  await assert.rejects(at(() => <Group>loose text</Group>, 0), /wrapped in <Text>/);
});

test('masks are expressed in the group they belong to', async () => {
  const scene = await at(
    () => (
      <Group x={100}>
        <Mask mode="invertedAlpha">
          <Circle radius={50} />
        </Mask>
        <Image src="photo.jpg" width={300} fit="cover" radius={12} />
      </Group>
    ),
    0,
  );
  const outer = kids(scene)[0]!;
  assert.equal(outer.x, 100);
  const inner = kids(outer)[0]!;
  assert.deepEqual(inner.mask, { node: { type: 'circle', radius: 50 }, mode: 'invertedAlpha' });
  assert.deepEqual(kids(inner), [{ type: 'image', width: 300, radius: 12, src: 'photo.jpg', fit: 'cover' }]);
  await assert.rejects(at(() => <Mask />, 0), /direct child of <Group>/);
});

test('media follows the timeline and volume can be a function', async () => {
  const Scene = () => (
    <Sequence from={30}>
      <Video src="clip.mp4" startFrom={60} playbackRate={2} volume={(f) => f / 10} width={640} />
      <Audio src="music.mp3" endAt={45} muted />
    </Sequence>
  );
  const [video, audio] = kids(await at(Scene, 36));
  // Frame 6 of the sequence: (60 + 6 * 2) / 30 seconds into the clip.
  assert.deepEqual(video, { type: 'video', width: 640, time: 2.4, volume: 0.6, playbackRate: 2, src: 'clip.mp4' });
  assert.deepEqual(audio, { type: 'audio', time: 0.2, volume: 0, playbackRate: 1, src: 'music.mp3' });
  assert.equal(kids(await at(Scene, 80)).length, 1, 'the sound ended at its endAt');
  await assert.rejects(at(() => <Image src="" />, 0), /src must be a path or URL/);
});

test('Html serializes DOM children to markup', async () => {
  const scene = await at(
    () => (
      <Sequence from={10}>
        <Html css=".a{color:red}" tailwind animated={false} pageProps={{ n: 1 }}>
          <div className="a" style={{ display: 'flex', fontSize: 20, lineHeight: 1.5, WebkitLineClamp: 2, '--gap': 4 } as never} data-x="1&2">
            a &lt; b {'<script>'}
            <br />
            <img src="x.png" alt="" hidden />
            <svg viewBox="0 0 10 10">
              <path d="M0 0" strokeWidth={2} strokeLinecap="round" />
            </svg>
            <button onClick={() => {}} disabled={false}>
              ok
            </button>
          </div>
        </Html>
      </Sequence>
    ),
    25,
  );
  const html = kids(scene)[0]!;
  assert.equal(
    html.html,
    '<div class="a" style="display:flex;font-size:20px;line-height:1.5;-webkit-line-clamp:2;--gap:4;" data-x="1&amp;2">' +
      'a &lt; b &lt;script&gt;<br><img src="x.png" alt="" hidden>' +
      '<svg viewBox="0 0 10 10"><path d="M0 0" stroke-width="2" stroke-linecap="round"></path></svg>' +
      '<button>ok</button></div>',
  );
  assert.deepEqual(
    { x: html.x, y: html.y, width: html.width, height: html.height, frame: html.frame, fps: html.fps, duration: html.duration },
    { x: 500, y: 250, width: 1000, height: 500, frame: 15, fps: 30, duration: 90 },
  );
  assert.equal(html.css, '.a{color:red}');
  assert.match(html.head as string, /tailwindcss/);
  assert.equal(html.animated, false);
  assert.deepEqual(html.props, { n: 1 });
  await assert.rejects(at(() => <div />, 0), /only be used inside <Html>/);
  await assert.rejects(
    at(
      () => (
        <Html>
          <Rect width={1} height={1} />
        </Html>
      ),
      0,
    ),
    /cannot be used inside <Html>/,
  );
});

test('TransitionSeries overlaps scenes and applies presentations', async () => {
  const Scene = () => (
    <TransitionSeries>
      <TransitionSeries.Sequence durationInFrames={40}>
        <Marker id={1} />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={slide({ direction: 'from-right' })} timing={linearTiming({ durationInFrames: 10 })} />
      <TransitionSeries.Sequence durationInFrames={40}>
        <Marker id={2} />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={wipe({ direction: 'from-left' })} timing={linearTiming({ durationInFrames: 10 })} />
      <TransitionSeries.Sequence durationInFrames={40}>
        <Marker id={3} />
      </TransitionSeries.Sequence>
      <TransitionSeries.Transition presentation={fade()} timing={linearTiming({ durationInFrames: 10 })} />
    </TransitionSeries>
  );
  assert.deepEqual(kids(await at(Scene, 10)), [{ type: 'rect', width: 10, height: 1 }]);

  // Frame 35: half way through the slide. Both scenes are on screen, offset by half a width.
  const [leaving, entering] = kids(await at(Scene, 35));
  assert.deepEqual({ x: leaving!.x, y: leaving!.y }, { x: -500, y: -0 });
  assert.deepEqual({ x: entering!.x, y: entering!.y }, { x: 500, y: 0 });
  assert.equal(kids(entering!)[0]!.width, 5, 'the second scene started at frame 30');

  // Frame 65: the third scene is revealed through a growing mask.
  const wiped = kids(await at(Scene, 65))[1]!;
  const mask = (kids(wiped)[0]!.mask as { node: WireNode }).node;
  assert.equal(mask.type, 'rect');
  assert.equal(mask.width, 500);

  // The trailing transition fades the last scene... which a fade leaves to its successor,
  // so the scene simply ends with the series.
  assert.equal(kids(await at(Scene, 99)).length, 1);
  assert.equal(kids(await at(Scene, 100)).length, 0);
});

test('delayRender holds the frame until data arrives', async () => {
  let loads = 0;
  const Loader = () => {
    const [value, setValue] = useState<number | null>(null);
    const [handle] = useState(() => delayRender('loading'));
    useEffect(() => {
      loads++;
      const timer = setTimeout(() => {
        setValue(321);
        continueRender(handle);
      }, 20);
      return () => clearTimeout(timer);
    }, [handle]);
    return value === null ? null : <Rect width={value} height={1} />;
  };
  const scene = await at(Loader, 0);
  assert.deepEqual(kids(scene), [{ type: 'rect', width: 321, height: 1 }]);
  assert.equal(loads, 1);
});

test('state set in effects is flushed before the frame is read', async () => {
  const Scene = () => {
    const [n, setN] = useState(1);
    useEffect(() => setN(2), []);
    return <Background fill={n === 2 ? '#00ff00' : '#ff0000'} />;
  };
  assert.equal(kids(await at(Scene, 0))[0]!.fill, '#00ff00');
});

test('errors in components reject with the original message', async () => {
  const Broken = () => {
    throw new Error('boom from component');
  };
  await assert.rejects(at(Broken, 0), /boom from component/);
  await assert.rejects(at(() => <Rect width={NaN} height={1} />, 0), /<Rect>: width must be a finite number/);
});
