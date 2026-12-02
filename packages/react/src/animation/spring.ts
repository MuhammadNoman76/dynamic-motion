export interface SpringConfig {
  /** How quickly the motion settles. Default 10. */
  damping: number;
  /** Weight of the object; heavier is slower. Default 1. */
  mass: number;
  /** Bounciness of the spring. Default 100. */
  stiffness: number;
  /** Stop at the target instead of overshooting. Default false. */
  overshootClamping: boolean;
}

export interface SpringOptions {
  frame: number;
  fps: number;
  config?: Partial<SpringConfig>;
  from?: number;
  to?: number;
  /** Stretch the animation to exactly this many frames. */
  durationInFrames?: number;
  /** How close to the target counts as "arrived" when measuring. Default 0.005. */
  durationRestThreshold?: number;
  /** Start after this many frames. */
  delay?: number;
  /** Play the animation backwards. */
  reverse?: boolean;
}

const DEFAULTS: SpringConfig = { damping: 10, mass: 1, stiffness: 100, overshootClamping: false };

/**
 * Position of a unit spring `t` seconds after release, in closed form. Exact at any
 * time, so fractional frames (motion blur) and random access cost nothing.
 *
 * Damping ratios of 1 and above are treated as critically damped, like Remotion and
 * React Native do. That is what makes the popular `damping: 200` a quick, smooth ease
 * rather than a very slow crawl.
 */
function unitSpring(t: number, c: SpringConfig): number {
  if (t <= 0) return 0;
  const w0 = Math.sqrt(c.stiffness / c.mass);
  const zeta = c.damping / (2 * Math.sqrt(c.stiffness * c.mass));
  if (zeta < 1) {
    const wd = w0 * Math.sqrt(1 - zeta * zeta);
    return 1 - Math.exp(-zeta * w0 * t) * (Math.cos(wd * t) + ((zeta * w0) / wd) * Math.sin(wd * t));
  }
  return 1 - Math.exp(-w0 * t) * (1 + w0 * t);
}

const measured = new Map<string, number>();

/** Number of frames a spring needs to come to rest. */
export function measureSpring(options: {
  fps: number;
  config?: Partial<SpringConfig>;
  threshold?: number;
}): number {
  const c = { ...DEFAULTS, ...options.config };
  const threshold = options.threshold ?? 0.005;
  if (!(options.fps > 0)) throw new RangeError('measureSpring: fps must be positive');
  if (!(threshold > 0)) throw new RangeError('measureSpring: threshold must be positive');
  const key = `${options.fps}|${c.damping}|${c.mass}|${c.stiffness}|${c.overshootClamping}|${threshold}`;
  const cached = measured.get(key);
  if (cached !== undefined) return cached;

  const w0 = Math.sqrt(c.stiffness / c.mass);
  const zeta = c.damping / (2 * Math.sqrt(c.stiffness * c.mass));
  const limit = options.fps * 600;
  let last = 0;
  for (let f = 0; f <= limit; f++) {
    const t = f / options.fps;
    let x = unitSpring(t, c);
    if (c.overshootClamping) x = Math.min(x, 1);
    const away = Math.abs(1 - x) >= threshold;
    if (away) last = f;
    if (zeta >= 1) {
      // Without oscillation the spring only ever gets closer.
      if (!away) break;
    } else if (Math.exp(-zeta * w0 * t) / Math.sqrt(1 - zeta * zeta) < threshold) {
      // Once the decay envelope is below the threshold it can never leave it again.
      break;
    }
  }
  const frames = last + 1;
  measured.set(key, frames);
  return frames;
}

/**
 * A physically based animation from `from` to `to`, with the same options as Remotion's
 * `spring()`:
 *
 * ```ts
 * const scale = spring({ frame, fps, config: { damping: 12 } });
 * const y = spring({ frame, fps, from: 80, to: 0, delay: 10, durationInFrames: 30 });
 * ```
 */
export function spring(options: SpringOptions): number {
  const { frame, fps, from = 0, to = 1, delay = 0, reverse = false } = options;
  if (typeof frame !== 'number' || Number.isNaN(frame)) {
    throw new TypeError(`spring: frame must be a number, got ${String(frame)}`);
  }
  if (!(fps > 0)) throw new RangeError(`spring: fps must be positive, got ${String(fps)}`);
  const c = { ...DEFAULTS, ...options.config };
  const natural =
    options.durationInFrames !== undefined || reverse
      ? measureSpring({ fps, config: c, threshold: options.durationRestThreshold })
      : 0;
  const duration = options.durationInFrames ?? natural;
  let f = frame - delay;
  if (reverse) f = duration - f;
  if (f <= 0) return from;
  if (options.durationInFrames !== undefined) {
    if (f >= options.durationInFrames) return to;
    f *= natural / options.durationInFrames;
  }
  let x = unitSpring(f / fps, c);
  if (c.overshootClamping) x = Math.min(x, 1);
  return from + (to - from) * x;
}
