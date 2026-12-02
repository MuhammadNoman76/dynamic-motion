import type { EasingFunction } from './easing.js';

export type ExtrapolateType = 'extend' | 'identity' | 'clamp' | 'wrap';

export interface InterpolateOptions {
  easing?: EasingFunction;
  /** What happens left of the input range. Default `extend`. */
  extrapolateLeft?: ExtrapolateType;
  /** What happens right of the input range. Default `extend`. */
  extrapolateRight?: ExtrapolateType;
}

function segment(
  input: number,
  [inMin, inMax]: [number, number],
  [outMin, outMax]: [number, number],
  easing: EasingFunction,
  left: ExtrapolateType,
  right: ExtrapolateType,
): number {
  let v = input;
  if (v < inMin) {
    if (left === 'identity') return v;
    if (left === 'clamp') v = inMin;
    else if (left === 'wrap') {
      const range = inMax - inMin;
      v = ((((v - inMin) % range) + range) % range) + inMin;
    }
  }
  if (v > inMax) {
    if (right === 'identity') return v;
    if (right === 'clamp') v = inMax;
    else if (right === 'wrap') {
      const range = inMax - inMin;
      v = ((((v - inMin) % range) + range) % range) + inMin;
    }
  }
  if (outMin === outMax) return outMin;
  if (inMin === inMax) return input <= inMin ? outMin : outMax;
  const t = (v - inMin) / (inMax - inMin);
  return outMin + easing(t) * (outMax - outMin);
}

/**
 * Map `input` from one range to another, like Remotion's `interpolate`:
 *
 * ```ts
 * const opacity = interpolate(frame, [0, 20], [0, 1], { extrapolateRight: 'clamp' });
 * const x = interpolate(frame, [0, 30, 60], [0, 400, 0], { easing: Easing.inOut(Easing.cubic) });
 * ```
 */
export function interpolate(
  input: number,
  inputRange: readonly number[],
  outputRange: readonly number[],
  options: InterpolateOptions = {},
): number {
  if (inputRange.length !== outputRange.length) {
    throw new Error(
      `interpolate: inputRange (${inputRange.length}) and outputRange (${outputRange.length}) must have the same length`,
    );
  }
  if (inputRange.length < 2) {
    throw new Error('interpolate: ranges need at least 2 values');
  }
  for (let i = 1; i < inputRange.length; i++) {
    if (!(inputRange[i]! > inputRange[i - 1]!)) {
      throw new Error(`interpolate: inputRange must be strictly increasing, got [${inputRange.join(', ')}]`);
    }
  }
  if (typeof input !== 'number' || Number.isNaN(input)) {
    throw new TypeError(`interpolate: input must be a number, got ${String(input)}`);
  }
  let i = 1;
  while (i < inputRange.length - 1 && input > inputRange[i]!) i++;
  return segment(
    input,
    [inputRange[i - 1]!, inputRange[i]!],
    [outputRange[i - 1]!, outputRange[i]!],
    options.easing ?? ((t) => t),
    options.extrapolateLeft ?? 'extend',
    options.extrapolateRight ?? 'extend',
  );
}

/** `interpolate` clamped on both sides: the right choice for most fades and moves. */
export function clampedInterpolate(
  input: number,
  inputRange: readonly number[],
  outputRange: readonly number[],
  easing?: EasingFunction,
): number {
  return interpolate(input, inputRange, outputRange, {
    easing,
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
}
