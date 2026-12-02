import type { Gradient } from './types.js';

type Stops = readonly string[] | readonly (readonly [number, string])[];

function split(stops: Stops): { colors?: string[]; stops?: [number, string][] } {
  if (stops.length < 2) throw new Error('A gradient needs at least two colors');
  return typeof stops[0] === 'string'
    ? { colors: stops as string[] }
    : { stops: (stops as [number, string][]).map(([offset, color]) => [offset, color]) };
}

/**
 * A linear gradient. `angle` is in degrees like CSS (`0` = bottom to top, `90` = left to
 * right, `180` = top to bottom). Pass colors for even spacing or `[offset, color]` pairs.
 *
 * ```tsx
 * <Rect width={400} height={200} fill={linearGradient(135, ['#6366f1', '#ec4899'])} />
 * ```
 */
export function linearGradient(angle: number, stops: Stops): Gradient {
  return { linear: { angle, ...split(stops) } };
}

/** A linear gradient between two points of the shape's box (`[0, 0]` top-left, `[1, 1]` bottom-right). */
export function linearGradientBetween(
  from: readonly [number, number],
  to: readonly [number, number],
  stops: Stops,
): Gradient {
  return { linear: { from: [from[0], from[1]], to: [to[0], to[1]], ...split(stops) } };
}

/** A radial gradient, by default from the centre of the shape to its edge. */
export function radialGradient(
  stops: Stops,
  options: { center?: readonly [number, number]; radius?: number } = {},
): Gradient {
  return {
    radial: {
      ...split(stops),
      ...(options.center ? { center: [options.center[0], options.center[1]] as [number, number] } : {}),
      ...(options.radius !== undefined ? { radius: options.radius } : {}),
    },
  };
}

/** A sweep (conic) gradient around the centre of the shape. */
export function sweepGradient(
  stops: Stops,
  options: { center?: readonly [number, number]; angle?: number } = {},
): Gradient {
  return {
    sweep: {
      ...split(stops),
      ...(options.center ? { center: [options.center[0], options.center[1]] as [number, number] } : {}),
      ...(options.angle !== undefined ? { angle: options.angle } : {}),
    },
  };
}
