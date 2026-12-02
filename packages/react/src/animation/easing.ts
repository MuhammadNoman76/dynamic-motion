/** An easing function maps progress `0..1` to eased progress. */
export type EasingFunction = (t: number) => number;

/** Solve a CSS cubic-bezier timing curve for `x` and return `y`. */
function bezier(x1: number, y1: number, x2: number, y2: number): EasingFunction {
  if (!(x1 >= 0 && x1 <= 1 && x2 >= 0 && x2 <= 1)) {
    throw new RangeError('Easing.bezier: x values must be between 0 and 1');
  }
  if (x1 === y1 && x2 === y2) return (t) => t;
  const cx = 3 * x1;
  const bx = 3 * (x2 - x1) - cx;
  const ax = 1 - cx - bx;
  const cy = 3 * y1;
  const by = 3 * (y2 - y1) - cy;
  const ay = 1 - cy - by;
  const sampleX = (t: number) => ((ax * t + bx) * t + cx) * t;
  const sampleY = (t: number) => ((ay * t + by) * t + cy) * t;
  const slopeX = (t: number) => (3 * ax * t + 2 * bx) * t + cx;
  return (x) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    // Newton-Raphson, falling back to bisection where the slope is too flat.
    let t = x;
    for (let i = 0; i < 8; i++) {
      const err = sampleX(t) - x;
      if (Math.abs(err) < 1e-7) return sampleY(t);
      const d = slopeX(t);
      if (Math.abs(d) < 1e-6) break;
      t -= err / d;
    }
    let lo = 0;
    let hi = 1;
    t = x;
    for (let i = 0; i < 40; i++) {
      const v = sampleX(t);
      if (Math.abs(v - x) < 1e-7) break;
      if (v < x) lo = t;
      else hi = t;
      t = (lo + hi) / 2;
    }
    return sampleY(t);
  };
}

const bounce: EasingFunction = (t) => {
  if (t < 1 / 2.75) return 7.5625 * t * t;
  if (t < 2 / 2.75) {
    const u = t - 1.5 / 2.75;
    return 7.5625 * u * u + 0.75;
  }
  if (t < 2.5 / 2.75) {
    const u = t - 2.25 / 2.75;
    return 7.5625 * u * u + 0.9375;
  }
  const u = t - 2.625 / 2.75;
  return 7.5625 * u * u + 0.984375;
};

/**
 * Easing curves with the same API as Remotion and React Native, so existing code ports
 * unchanged: `Easing.out(Easing.cubic)`, `Easing.bezier(0.22, 1, 0.36, 1)`, ...
 */
export const Easing = {
  step0: ((t) => (t > 0 ? 1 : 0)) as EasingFunction,
  step1: ((t) => (t >= 1 ? 1 : 0)) as EasingFunction,
  linear: ((t) => t) as EasingFunction,
  ease: bezier(0.42, 0, 1, 1),
  quad: ((t) => t * t) as EasingFunction,
  cubic: ((t) => t * t * t) as EasingFunction,
  poly:
    (n: number): EasingFunction =>
    (t) =>
      Math.pow(t, n),
  sin: ((t) => 1 - Math.cos((t * Math.PI) / 2)) as EasingFunction,
  circle: ((t) => 1 - Math.sqrt(1 - t * t)) as EasingFunction,
  exp: ((t) => Math.pow(2, 10 * (t - 1))) as EasingFunction,
  elastic(bounciness = 1): EasingFunction {
    const p = bounciness * Math.PI;
    return (t) => 1 - Math.pow(Math.cos((t * Math.PI) / 2), 3) * Math.cos(t * p);
  },
  back(s = 1.70158): EasingFunction {
    return (t) => t * t * ((s + 1) * t - s);
  },
  bounce,
  bezier,
  in(easing: EasingFunction): EasingFunction {
    return easing;
  },
  out(easing: EasingFunction): EasingFunction {
    return (t) => 1 - easing(1 - t);
  },
  inOut(easing: EasingFunction): EasingFunction {
    return (t) => (t < 0.5 ? easing(t * 2) / 2 : 1 - easing((1 - t) * 2) / 2);
  },
} as const;
