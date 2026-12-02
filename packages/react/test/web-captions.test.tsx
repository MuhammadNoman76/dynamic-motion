import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  AbsoluteFill,
  Captions,
  Html,
  Lottie,
  Rive,
  Sequence,
  ThreeCanvas,
  captionAt,
  createCaptionPages,
  parseSrt,
  parseVtt,
  renderFrame,
  serializeSrt,
  useCurrentFrame,
  webComponent,
  whisperToCaptions,
  type Caption,
  type WireNode,
} from '../src/index.js';

const at = (component: () => unknown, frame: number) =>
  renderFrame(component as never, { frame, width: 1000, height: 500, fps: 30, durationInFrames: 100 });
const kids = (n: WireNode) => n.children ?? [];

test('web components become browser layers that carry their props', async () => {
  const Chart = webComponent('test:Chart', ({ values }: { values: number[] }) => <div>{values.length}</div>);
  const scene = await at(
    () => (
      <Sequence from={10}>
        <Chart values={[1, 2, 3]} />
        <Chart values={[4]} layer={{ width: 400, height: 300, x: 250, y: 200, opacity: 0.5, blur: 4, animated: false }} />
      </Sequence>
    ),
    25,
  );
  const [full, placed] = kids(scene);
  assert.equal(full!.type, 'html');
  assert.deepEqual(
    { x: full!.x, y: full!.y, width: full!.width, height: full!.height, frame: full!.frame, duration: full!.duration },
    { x: 500, y: 250, width: 1000, height: 500, frame: 15, duration: 90 },
    'covers the frame by default and follows the sequence',
  );
  assert.equal(full!.animated, true, 'captured every frame unless told otherwise');
  assert.equal(full!.sound, true, 'sounds inside are looked up by default');
  assert.deepEqual(full!.props, { component: 'test:Chart', props: { values: [1, 2, 3] }, composition: 'test' });
  // Without a worker there is no page yet; the layer names the component instead.
  assert.equal(full!.url, 'web:test:Chart');
  assert.deepEqual(
    { x: placed!.x, y: placed!.y, width: placed!.width, height: placed!.height, opacity: placed!.opacity, animated: placed!.animated },
    { x: 250, y: 200, width: 400, height: 300, opacity: 0.5, animated: false },
  );
  assert.deepEqual(placed!.effects, [{ type: 'blur', radius: 4 }]);
  assert.throws(() => webComponent('', () => null), /non-empty string/);
  const Quiet = webComponent('test:Quiet', () => null);
  const quiet = kids(await at(() => <Quiet layer={{ silent: true }} />, 0))[0]!;
  assert.equal(quiet.sound, undefined);
});

test('ready-made integrations are web components', async () => {
  const scene = await at(
    () => (
      <>
        <Lottie src="a.json" loop layer={{ width: 200, height: 200 }} />
        <Rive src="b.riv" animation="idle" />
      </>
    ),
    0,
  );
  const [lottie, rive] = kids(scene);
  assert.deepEqual((lottie!.props as any).component, 'dynamic-motion:Lottie');
  assert.equal(lottie!.sound, undefined, 'built-in animations are silent');
  assert.deepEqual((lottie!.props as any).props, { src: 'a.json', loop: true });
  assert.equal(lottie!.width, 200);
  assert.deepEqual((rive!.props as any).props, { src: 'b.riv', animation: 'idle' });
  // three.js needs a real canvas, so it only works inside a web component.
  await assert.rejects(
    at(() => <ThreeCanvas onCreate={() => {}} />, 0),
    /inside a component created with webComponent/,
  );
});

test('AbsoluteFill is a plain element for web content', async () => {
  const scene = await at(
    () => (
      <Html>
        <AbsoluteFill style={{ background: 'red' }} className="fill">
          x
        </AbsoluteFill>
      </Html>
    ),
    0,
  );
  const html = kids(scene)[0]!.html as string;
  assert.match(html, /^<div class="fill" style="position:absolute;top:0;left:0;right:0;bottom:0;width:100%;height:100%;display:flex;flex-direction:column;background:red;">x<\/div>$/);
});

const SRT = `1
00:00:01,000 --> 00:00:02,500
Hello <i>there</i>

2
00:00:03,000 --> 00:00:04,250
Second line
with a break
`;

test('subtitles are read from SRT and WebVTT and written back', () => {
  const srt = parseSrt(SRT);
  assert.deepEqual(srt, [
    { text: 'Hello there', startMs: 1000, endMs: 2500 },
    { text: 'Second line\nwith a break', startMs: 3000, endMs: 4250 },
  ]);
  assert.deepEqual(parseSrt(SRT.replace(/\n/g, '\r\n')), srt, 'Windows line endings');
  const vtt = parseVtt(
    'WEBVTT - title\n\nNOTE a comment\nover two lines\n\nintro\n00:01.000 --> 00:02.500 align:start\n<v Anna>Hello there\n\n01:00:03.000 --> 01:00:04.250\nLate\n',
  );
  assert.deepEqual(vtt, [
    { text: 'Hello there', startMs: 1000, endMs: 2500 },
    { text: 'Late', startMs: 3_603_000, endMs: 3_604_250 },
  ]);
  assert.equal(serializeSrt(srt), SRT.replace('<i>there</i>', 'there'));
  assert.deepEqual(parseSrt(serializeSrt(srt)), srt, 'round trip');
  assert.throws(() => parseSrt('1\nnot a time --> 00:00:01,000\nx'), /caption time/);
});

test('speech-to-text transcripts convert to captions', () => {
  const whisperCpp = {
    transcription: [
      { offsets: { from: 0, to: 480 }, text: ' Hello' },
      { offsets: { from: 480, to: 900 }, text: ' world' },
      { offsets: { from: 900, to: 900 }, text: ' ' },
    ],
  };
  assert.deepEqual(whisperToCaptions(whisperCpp), [
    { text: ' Hello', startMs: 0, endMs: 480 },
    { text: ' world', startMs: 480, endMs: 900 },
  ]);
  const openAi = { words: [{ word: 'Hello', start: 0.12, end: 0.5 }, { word: 'world', start: 0.5, end: 1.01 }] };
  assert.deepEqual(whisperToCaptions(openAi), [
    { text: 'Hello', startMs: 120, endMs: 500 },
    { text: 'world', startMs: 500, endMs: 1010 },
  ]);
  assert.deepEqual(whisperToCaptions({ segments: [{ text: ' A sentence.', start: 1, end: 2.5 }] }), [
    { text: ' A sentence.', startMs: 1000, endMs: 2500 },
  ]);
  assert.throws(() => whisperToCaptions({ text: 'just text' }), /Unrecognised transcript/);
});

const WORDS: Caption[] = ['one', 'two', 'three', 'four', 'five'].map((text, i) => ({
  text: ` ${text}`,
  startMs: i * 400,
  endMs: i * 400 + 350,
}));

test('captions group into pages and report the spoken word', () => {
  const pages = createCaptionPages({ captions: WORDS, combineWithinMs: 1000 });
  assert.deepEqual(pages.map((p) => p.text), ['one two three', 'four five']);
  assert.deepEqual(pages.map((p) => [p.startMs, p.endMs]), [[0, 1200], [1200, 1950]], 'short gaps are closed');
  assert.equal(pages[0]!.tokens[1]!.text, 'two');
  assert.deepEqual(createCaptionPages({ captions: WORDS, combineWithinMs: 1 }).map((p) => p.text), ['one', 'two', 'three', 'four', 'five']);
  assert.deepEqual(createCaptionPages({ captions: WORDS, combineWithinMs: 5000, maxChars: 8 }).map((p) => p.text), ['one two', 'three', 'four', 'five']);

  assert.equal(captionAt(pages, -10), null);
  const mid = captionAt(pages, 450)!;
  assert.deepEqual([mid.index, mid.activeToken, mid.page.text], [0, 1, 'one two three']);
  assert.ok(Math.abs(mid.progress - 0.375) < 1e-9);
  assert.equal(captionAt(pages, 1300)!.index, 1);
  assert.equal(captionAt(pages, 1950), null, 'gone after the last page');
});

test('Captions draws the page and highlights the spoken word', async () => {
  const Subtitles = () => (
    <Captions captions={WORDS} combineWithinMs={1000} x={500} y={400} fontSize={50} highlightColor="#ff0000" highlightScale={1.2} />
  );
  // 0.45 s = frame 13.5: the second word of "one two three" is being spoken.
  const text = kids(await at(Subtitles, 13.5))[0]!;
  assert.deepEqual({ type: text.type, text: text.text, x: text.x, y: text.y, fontSize: text.fontSize, fontWeight: text.fontWeight }, {
    type: 'text', text: 'one two three', x: 500, y: 400, fontSize: 50, fontWeight: 800,
  });
  const glyphs = text.glyphs as { color?: string; scale?: number }[];
  assert.deepEqual(
    glyphs.map((g) => (g.color ? 'H' : '.')).join(''),
    '....HHH......',
    'only the letters of "two" are highlighted',
  );
  assert.equal(glyphs[4]!.scale, 1.2);
  assert.equal(kids(await at(Subtitles, 75)).length, 0, 'nothing after the captions end');

  // With an outline, the outline is a separate layer behind the letters.
  const Outlined = () => <Captions captions={WORDS} stroke="#000" strokeWidth={6} shadow={{ blur: 4 }} />;
  const group = kids(await at(Outlined, 3))[0]!;
  const [outline, fill] = kids(group);
  assert.equal(outline!.fill, null);
  assert.deepEqual(outline!.stroke, { paint: '#000', width: 6, join: 'round' });
  assert.ok(outline!.effects, 'the shadow belongs to the outline');
  assert.equal(fill!.stroke, undefined);
  assert.equal((fill!.glyphs as { color?: string }[])[0]!.color, '#facc15');
});

test('captions follow the sequence they are placed in', async () => {
  const Probe = () => <Captions captions={WORDS} combineWithinMs={1} />;
  const Scene = () => (
    <Sequence from={30}>
      <Probe />
      <Frame />
    </Sequence>
  );
  const Frame = () => {
    useCurrentFrame();
    return null;
  };
  assert.equal(kids(await at(Scene, 29)).length, 0);
  assert.equal(kids(await at(Scene, 31))[0]!.text, 'one');
  assert.equal(kids(await at(Scene, 30 + 13))[0]!.text, 'two');
});
