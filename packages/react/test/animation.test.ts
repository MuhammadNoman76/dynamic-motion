import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  Easing,
  formatColor,
  interpolate,
  interpolateColors,
  measureSpring,
  noise2D,
  noise3D,
  parseColor,
  random,
  spring,
  withAlpha,
} from '../src/index.js';

const near = (a: number, b: number, eps = 1e-6) =>
  assert.ok(Math.abs(a - b) <= eps, `${a} is not within ${eps} of ${b}`);

test('interpolate maps, extends and clamps like Remotion', () => {
  assert.equal(interpolate(5, [0, 10], [0, 100]), 50);
  assert.equal(interpolate(15, [0, 10], [0, 100]), 150, 'extends by default');
  assert.equal(interpolate(15, [0, 10], [0, 100], { extrapolateRight: 'clamp' }), 100);
  assert.equal(interpolate(-5, [0, 10], [0, 100], { extrapolateLeft: 'clamp' }), 0);
  assert.equal(interpolate(-5, [0, 10], [0, 100], { extrapolateLeft: 'identity' }), -5);
  assert.equal(interpolate(12, [0, 10], [0, 100], { extrapolateRight: 'wrap' }), 20);
  assert.equal(interpolate(15, [0, 10, 20], [0, 100, 0]), 50, 'multi-segment');
  assert.equal(interpolate(5, [0, 10], [0, 100], { easing: Easing.quad }), 25);
  assert.throws(() => interpolate(1, [0, 10], [0]), /same length/);
  assert.throws(() => interpolate(1, [10, 0], [0, 1]), /strictly increasing/);
  assert.throws(() => interpolate(NaN, [0, 1], [0, 1]), /must be a number/);
});

test('easing curves hit their end points and match CSS beziers', () => {
  for (const e of [Easing.linear, Easing.ease, Easing.quad, Easing.cubic, Easing.sin, Easing.circle, Easing.bounce]) {
    near(e(0), 0, 1e-3);
    near(e(1), 1, 1e-3);
  }
  near(Easing.exp(1), 1);
  near(Easing.out(Easing.cubic)(0.5), 0.875);
  near(Easing.inOut(Easing.quad)(0.25), 0.125);
  near(Easing.inOut(Easing.quad)(0.75), 0.875);
  // CSS `ease-in-out` is cubic-bezier(0.42, 0, 0.58, 1): symmetric around the middle.
  const inOut = Easing.bezier(0.42, 0, 0.58, 1);
  near(inOut(0.5), 0.5, 1e-4);
  near(inOut(0.25) + inOut(0.75), 1, 1e-4);
  near(Easing.bezier(0.25, 0.1, 0.25, 1)(0.5), 0.8024, 1e-3);
  assert.ok(Easing.back()(0.3) < 0, 'back overshoots backwards');
  assert.throws(() => Easing.bezier(1.5, 0, 1, 1));
});

test('spring starts at from, settles at to and overshoots when underdamped', () => {
  assert.equal(spring({ frame: 0, fps: 30 }), 0);
  near(spring({ frame: 300, fps: 30 }), 1, 1e-4);
  assert.ok(spring({ frame: 10, fps: 30 }) > 1, 'default config overshoots');
  assert.ok(spring({ frame: 10, fps: 30, config: { overshootClamping: true } }) <= 1);
  near(spring({ frame: 300, fps: 30, from: 100, to: 20 }), 20, 1e-2);
  assert.equal(spring({ frame: 4, fps: 30, delay: 5 }), 0);
  near(spring({ frame: 15, fps: 30, delay: 5 }), spring({ frame: 10, fps: 30 }));
  // Fractional frames are exact, not interpolated between simulation steps.
  const mid = spring({ frame: 4.5, fps: 30 });
  assert.ok(mid > spring({ frame: 4, fps: 30 }) && mid < spring({ frame: 5, fps: 30 }));
  // Half the frame rate, half the frames, same moment in time.
  near(spring({ frame: 20, fps: 60 }), spring({ frame: 10, fps: 30 }));
  assert.throws(() => spring({ frame: NaN, fps: 30 }));
  assert.throws(() => spring({ frame: 1, fps: 0 }));
});

test('heavily damped springs behave as critically damped, like Remotion', () => {
  const smooth = { damping: 200 };
  assert.equal(measureSpring({ fps: 30, config: smooth }), 23);
  const values = Array.from({ length: 40 }, (_, f) => spring({ frame: f, fps: 30, config: smooth }));
  assert.ok(values.every((v, i) => i === 0 || v >= values[i - 1]!), 'never moves backwards');
  assert.ok(values.every((v) => v <= 1), 'never overshoots');
  near(values[10]!, 0.8454, 1e-3);
});

test('spring durations can be measured, stretched and reversed', () => {
  const natural = measureSpring({ fps: 30 });
  assert.ok(natural > 20 && natural < 40, `natural duration ${natural}`);
  assert.equal(spring({ frame: 60, fps: 30, durationInFrames: 60 }), 1);
  near(
    spring({ frame: 30, fps: 30, durationInFrames: 60 }),
    spring({ frame: (30 * natural) / 60, fps: 30 }),
  );
  near(spring({ frame: 0, fps: 30, reverse: true }), spring({ frame: natural, fps: 30 }));
  assert.equal(spring({ frame: natural + 5, fps: 30, reverse: true }), 0);
});

test('colors parse, format and blend', () => {
  assert.deepEqual(parseColor('#f00'), [255, 0, 0, 1]);
  assert.deepEqual(parseColor('#00ff0080').map((v) => +v.toFixed(3)), [0, 255, 0, 0.502]);
  assert.deepEqual(parseColor('rgb(10, 20, 30)'), [10, 20, 30, 1]);
  assert.deepEqual(parseColor('rgba(10 20 30 / 50%)'), [10, 20, 30, 0.5]);
  assert.deepEqual(parseColor('hsl(120, 100%, 50%)').map(Math.round), [0, 255, 0, 1]);
  assert.deepEqual(parseColor('white'), [255, 255, 255, 1]);
  assert.throws(() => parseColor('not-a-color'));
  assert.equal(formatColor([255, 128, 0, 1]), '#ff8000');
  assert.equal(formatColor([255, 128, 0, 0.5]), '#ff800080');
  assert.equal(withAlpha('#ff0000', 0.25), '#ff000040');
  assert.equal(interpolateColors(0.5, [0, 1], ['#000000', '#ffffff']), '#808080');
  assert.equal(interpolateColors(5, [0, 1], ['#000000', '#ffffff']), '#ffffff', 'clamps');
  assert.equal(interpolateColors(0.5, [0, 1], ['#ff000000', '#ff0000']), '#ff000080');
  // Perceptual blending keeps the midpoint of red and green bright instead of muddy.
  const srgb = parseColor(interpolateColors(0.5, [0, 1], ['#ff0000', '#00ff00']));
  const oklab = parseColor(interpolateColors(0.5, [0, 1], ['#ff0000', '#00ff00'], { space: 'oklab' }));
  assert.ok(oklab[0] + oklab[1] > srgb[0] + srgb[1]);
});

test('random and noise are deterministic', () => {
  assert.equal(random('seed'), random('seed'));
  assert.notEqual(random('seed'), random('seed2'));
  assert.notEqual(random(1), random('1'));
  const values = Array.from({ length: 2000 }, (_, i) => random(i));
  assert.ok(values.every((v) => v >= 0 && v < 1));
  const mean = values.reduce((a, b) => a + b, 0) / values.length;
  assert.ok(Math.abs(mean - 0.5) < 0.03, `mean ${mean}`);
  assert.equal(noise2D('a', 1.5, 2.5), noise2D('a', 1.5, 2.5));
  assert.notEqual(noise2D('a', 1.5, 2.5), noise2D('b', 1.5, 2.5));
  for (let i = 0; i < 200; i++) {
    const v = noise3D('n', i * 0.37, i * 0.11, i * 0.05);
    assert.ok(v >= -1.01 && v <= 1.01);
  }
  // Smooth: neighbouring samples are close.
  assert.ok(Math.abs(noise2D('s', 3.2, 4.1) - noise2D('s', 3.21, 4.1)) < 0.05);
});
