/**
 * Dynamic Motion for React: write videos as components, render them with the native
 * engine. No browser in the render loop.
 *
 * @packageDocumentation
 */

// Animation.
export { Easing, type EasingFunction } from './animation/easing.js';
export {
  interpolate,
  clampedInterpolate,
  type ExtrapolateType,
  type InterpolateOptions,
} from './animation/interpolate.js';
export { spring, measureSpring, type SpringConfig, type SpringOptions } from './animation/spring.js';
export {
  interpolateColors,
  parseColor,
  formatColor,
  withAlpha,
  type ColorInterpolateOptions,
  type Rgba,
} from './animation/color.js';
export { random, randomRange, noise2D, noise3D } from './animation/random.js';

// Compositions and time.
export {
  Composition,
  Still,
  Folder,
  type CompositionProps,
  type StillProps,
  type CalculateMetadata,
  type CalculatedMetadata,
} from './core/composition.js';
export { useCurrentFrame, useCurrentTime, useVideoConfig, type VideoConfig } from './core/context.js';
export {
  Sequence,
  Series,
  Loop,
  Freeze,
  Speed,
  type SequenceProps,
  type SeriesSequenceProps,
  type LoopProps,
  type FreezeProps,
  type SpeedProps,
} from './core/timing.js';
export {
  TransitionSeries,
  fade,
  slide,
  cover,
  wipe,
  zoom,
  iris,
  blur,
  linearTiming,
  springTiming,
  type Presentation,
  type Timing,
  type TransitionDirection,
  type TransitionProps,
  type TransitionSequenceProps,
} from './core/transitions.js';
export {
  staticFile,
  getInputProps,
  loadFont,
  loadGoogleFont,
  delayRender,
  continueRender,
  cancelRender,
} from './core/env.js';

// Nodes.
export {
  Group,
  Rect,
  Circle,
  Ellipse,
  Line,
  Polygon,
  Polyline,
  RegularPolygon,
  Star,
  Arc,
  Path,
  Text,
  Image,
  Img,
  Video,
  OffthreadVideo,
  Audio,
  Html,
  Mask,
  Background,
  type BackgroundProps,
} from './nodes/components.js';
export { linearGradient, linearGradientBetween, radialGradient, sweepGradient } from './nodes/paint.js';
export type * from './nodes/types.js';

// Entry point and testing.
export { registerRoot, renderFrame } from './runtime.js';
export type { WireNode } from './render/tree.js';
