import { interpolate, type InterpolateOptions } from './interpolate.js';

/** Red, green, blue (0-255) and alpha (0-1). */
export type Rgba = [number, number, number, number];

const NAMED: Record<string, string> = {
  transparent: '00000000', black: '000000', white: 'ffffff', red: 'ff0000', green: '008000',
  lime: '00ff00', blue: '0000ff', yellow: 'ffff00', cyan: '00ffff', aqua: '00ffff',
  magenta: 'ff00ff', fuchsia: 'ff00ff', gray: '808080', grey: '808080', silver: 'c0c0c0',
  maroon: '800000', olive: '808000', navy: '000080', purple: '800080', teal: '008080',
  orange: 'ffa500', pink: 'ffc0cb', brown: 'a52a2a', gold: 'ffd700', indigo: '4b0082',
  violet: 'ee82ee', coral: 'ff7f50', salmon: 'fa8072', crimson: 'dc143c', tomato: 'ff6347',
  turquoise: '40e0d0', skyblue: '87ceeb', slategray: '708090', khaki: 'f0e68c', orchid: 'da70d6',
  beige: 'f5f5dc', ivory: 'fffff0', lavender: 'e6e6fa', plum: 'dda0dd', tan: 'd2b48c',
};

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  const hue = (((h % 360) + 360) % 360) / 360;
  if (s === 0) return [l * 255, l * 255, l * 255];
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const channel = (t: number) => {
    let u = t;
    if (u < 0) u += 1;
    if (u > 1) u -= 1;
    if (u < 1 / 6) return p + (q - p) * 6 * u;
    if (u < 1 / 2) return q;
    if (u < 2 / 3) return p + (q - p) * (2 / 3 - u) * 6;
    return p;
  };
  return [channel(hue + 1 / 3) * 255, channel(hue) * 255, channel(hue - 1 / 3) * 255];
}

/** Parse `#rgb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, `hsla()` and common color names. */
export function parseColor(input: string): Rgba {
  const s = input.trim().toLowerCase();
  let hex = s.startsWith('#') ? s.slice(1) : NAMED[s];
  if (hex !== undefined) {
    if (hex.length === 3 || hex.length === 4) hex = [...hex].map((c) => c + c).join('');
    if ((hex.length === 6 || hex.length === 8) && /^[0-9a-f]+$/.test(hex)) {
      const n = (i: number) => parseInt(hex!.slice(i, i + 2), 16);
      return [n(0), n(2), n(4), hex.length === 8 ? n(6) / 255 : 1];
    }
  }
  const fn = /^(rgba?|hsla?)\(([^)]*)\)$/.exec(s);
  if (fn) {
    const parts = fn[2]!.split(/[\s,/]+/).filter(Boolean);
    const num = (v: string | undefined, scale: number) => {
      if (v === undefined) return NaN;
      return v.endsWith('%') ? (parseFloat(v) / 100) * scale : parseFloat(v);
    };
    const alpha = parts[3] === undefined ? 1 : num(parts[3], 1);
    if (fn[1]!.startsWith('rgb')) {
      const rgb: Rgba = [num(parts[0], 255), num(parts[1], 255), num(parts[2], 255), alpha];
      if (rgb.every((v) => !Number.isNaN(v))) return rgb;
    } else {
      const h = parseFloat(parts[0] ?? '');
      const sat = num(parts[1], 1);
      const light = num(parts[2], 1);
      if (![h, sat, light, alpha].some(Number.isNaN)) {
        const hasPercent = (parts[1] ?? '').endsWith('%');
        const [r, g, b] = hslToRgb(h, hasPercent ? sat : sat / 100, hasPercent ? light : light / 100);
        return [r, g, b, alpha];
      }
    }
  }
  throw new Error(`Cannot parse color ${JSON.stringify(input)}`);
}

const hex2 = (v: number) =>
  Math.round(Math.min(255, Math.max(0, v)))
    .toString(16)
    .padStart(2, '0');

/** Format as `#rrggbb` or `#rrggbbaa`, which the renderer and CSS both understand. */
export function formatColor([r, g, b, a]: Rgba): string {
  const alpha = Math.min(1, Math.max(0, a));
  return `#${hex2(r)}${hex2(g)}${hex2(b)}${alpha >= 0.999 ? '' : hex2(alpha * 255)}`;
}

/** The same color with a different opacity. */
export function withAlpha(color: string, alpha: number): string {
  const [r, g, b] = parseColor(color);
  return formatColor([r, g, b, alpha]);
}

const toLinear = (c: number) => {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
};
const fromLinear = (v: number) =>
  (v <= 0.0031308 ? v * 12.92 : 1.055 * Math.pow(v, 1 / 2.4) - 0.055) * 255;

function toOklab([r, g, b]: Rgba): [number, number, number] {
  const [lr, lg, lb] = [toLinear(r), toLinear(g), toLinear(b)];
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function fromOklab([L, a, b]: [number, number, number]): [number, number, number] {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    fromLinear(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    fromLinear(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    fromLinear(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ];
}

export interface ColorInterpolateOptions extends InterpolateOptions {
  /**
   * `srgb` blends channel by channel like CSS and Remotion; `oklab` blends perceptually,
   * which keeps gradients between saturated colors from turning grey in the middle.
   */
  space?: 'srgb' | 'oklab';
}

/**
 * Blend between colors as `input` moves through `inputRange`. Clamps outside the range.
 *
 * ```ts
 * const background = interpolateColors(frame, [0, 60], ['#0f172a', '#7c3aed']);
 * ```
 */
export function interpolateColors(
  input: number,
  inputRange: readonly number[],
  outputRange: readonly string[],
  options: ColorInterpolateOptions = {},
): string {
  if (inputRange.length !== outputRange.length) {
    throw new Error('interpolateColors: inputRange and outputRange must have the same length');
  }
  const colors = outputRange.map(parseColor);
  const opts: InterpolateOptions = {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    ...options,
  };
  const channel = (pick: (c: Rgba) => number) =>
    interpolate(input, inputRange, colors.map(pick), opts);
  const alpha = channel((c) => c[3]);
  if (options.space === 'oklab') {
    const labs = colors.map(toOklab);
    const lab = [0, 1, 2].map((i) =>
      interpolate(input, inputRange, labs.map((l) => l[i]!), opts),
    ) as [number, number, number];
    const [r, g, b] = fromOklab(lab);
    return formatColor([r, g, b, alpha]);
  }
  return formatColor([channel((c) => c[0]), channel((c) => c[1]), channel((c) => c[2]), alpha]);
}
