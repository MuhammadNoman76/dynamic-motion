import {
  Children,
  Fragment,
  createElement,
  isValidElement,
  type ReactElement,
  type ReactNode,
} from 'react';
import type { EasingFunction } from '../animation/easing.js';
import { measureSpring, spring, type SpringConfig } from '../animation/spring.js';
import { TimelineContext, useConfig, useTimeline, type VideoConfig } from './context.js';

export type TransitionDirection = 'from-left' | 'from-right' | 'from-top' | 'from-bottom';

/** How a scene enters and how the previous one leaves. Progress goes from 0 to 1. */
export interface Presentation {
  enter(children: ReactNode, progress: number, config: VideoConfig): ReactNode;
  exit(children: ReactNode, progress: number, config: VideoConfig): ReactNode;
}

/** How long a transition takes and how its progress moves. */
export interface Timing {
  getDurationInFrames(options: { fps: number }): number;
  getProgress(options: { frame: number; fps: number }): number;
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));
const group = (props: Record<string, unknown>, children: ReactNode) =>
  createElement('dm-group', props, children);

const VECTORS: Record<TransitionDirection, [number, number]> = {
  'from-left': [-1, 0],
  'from-right': [1, 0],
  'from-top': [0, -1],
  'from-bottom': [0, 1],
};

/** Cross-dissolve. */
export function fade(): Presentation {
  return {
    enter: (c, p) => group({ opacity: clamp01(p) }, c),
    exit: (c) => c,
  };
}

/** The incoming scene pushes the outgoing one off screen. */
export function slide(options: { direction?: TransitionDirection } = {}): Presentation {
  const [dx, dy] = VECTORS[options.direction ?? 'from-right'];
  return {
    enter: (c, p, { width, height }) => group({ x: dx * width * (1 - p), y: dy * height * (1 - p) }, c),
    exit: (c, q, { width, height }) => group({ x: -dx * width * q, y: -dy * height * q }, c),
  };
}

/** The incoming scene slides over the outgoing one, which dims. */
export function cover(options: { direction?: TransitionDirection } = {}): Presentation {
  const [dx, dy] = VECTORS[options.direction ?? 'from-right'];
  return {
    enter: (c, p, { width, height }) => group({ x: dx * width * (1 - p), y: dy * height * (1 - p) }, c),
    exit: (c, q) => group({ brightness: 1 - 0.35 * clamp01(q) }, c),
  };
}

/** A straight edge reveals the incoming scene; `feather` softens the edge (pixels). */
export function wipe(options: { direction?: TransitionDirection; feather?: number } = {}): Presentation {
  const direction = options.direction ?? 'from-right';
  const feather = options.feather ?? 0;
  return {
    enter(c, p, { width: w, height: h }) {
      const pc = clamp01(p);
      const f2 = feather * 2;
      const rect =
        direction === 'from-left'
          ? { width: w * pc + f2, height: h * 3, anchor: [0, 0.5], x: -f2, y: h / 2 }
          : direction === 'from-right'
            ? { width: w * pc + f2, height: h * 3, anchor: [1, 0.5], x: w + f2, y: h / 2 }
            : direction === 'from-top'
              ? { width: w * 3, height: h * pc + f2, anchor: [0.5, 0], x: w / 2, y: -f2 }
              : { width: w * 3, height: h * pc + f2, anchor: [0.5, 1], x: w / 2, y: h + f2 };
      return group(
        {},
        createElement(Fragment, null, [
          createElement('dm-mask', { key: 'mask' }, createElement('dm-rect', { ...rect, blur: feather })),
          createElement(Fragment, { key: 'scene' }, c),
        ]),
      );
    },
    exit: (c) => c,
  };
}

/** The outgoing scene zooms through while the incoming one settles in. */
export function zoom(): Presentation {
  const about = (c: ReactNode, { width, height }: VideoConfig, scale: number, opacity: number) =>
    group({ pivot: [width / 2, height / 2], x: width / 2, y: height / 2, scale, opacity }, c);
  return {
    enter: (c, p, config) => about(c, config, 0.85 + 0.15 * p, clamp01(p)),
    exit: (c, q, config) => about(c, config, 1 + 0.35 * clamp01(q), 1 - clamp01(q)),
  };
}

/** A circle opens from the centre. */
export function iris(): Presentation {
  return {
    enter(c, p, { width, height }) {
      const radius = Math.max((Math.hypot(width, height) / 2) * clamp01(p), 0.01);
      return group(
        {},
        createElement(Fragment, null, [
          createElement(
            'dm-mask',
            { key: 'mask' },
            createElement('dm-circle', { radius, x: width / 2, y: height / 2 }),
          ),
          createElement(Fragment, { key: 'scene' }, c),
        ]),
      );
    },
    exit: (c) => c,
  };
}

/** Dissolve through blur. */
export function blur(options: { radius?: number } = {}): Presentation {
  const radius = options.radius ?? 40;
  return {
    enter: (c, p) => group({ blur: (1 - clamp01(p)) * radius, opacity: clamp01(p) }, c),
    exit: (c, q) => group({ blur: clamp01(q) * radius }, c),
  };
}

/** A transition of fixed length with an optional easing curve. */
export function linearTiming(options: { durationInFrames: number; easing?: EasingFunction }): Timing {
  const { durationInFrames, easing = (t: number) => t } = options;
  if (!(durationInFrames > 0)) throw new Error('linearTiming: durationInFrames must be positive');
  return {
    getDurationInFrames: () => durationInFrames,
    getProgress: ({ frame }) => easing(clamp01(frame / durationInFrames)),
  };
}

/** A transition driven by a spring; its length follows from the spring unless given. */
export function springTiming(
  options: { config?: Partial<SpringConfig>; durationInFrames?: number } = {},
): Timing {
  const config = { damping: 200, ...options.config };
  return {
    getDurationInFrames: ({ fps }) => options.durationInFrames ?? measureSpring({ fps, config }),
    getProgress: ({ frame, fps }) =>
      spring({ frame, fps, config, durationInFrames: options.durationInFrames }),
  };
}

export interface TransitionSequenceProps {
  durationInFrames: number;
  name?: string;
  children?: ReactNode;
}

export interface TransitionProps {
  /** Default `fade()`. */
  presentation?: Presentation;
  /** Default 15 frames, eased. */
  timing?: Timing;
}

function TransitionSequence(_props: TransitionSequenceProps): ReactElement | null {
  throw new Error('<TransitionSeries.Sequence> must be a direct child of <TransitionSeries>');
}

function Transition(_props: TransitionProps): ReactElement | null {
  throw new Error('<TransitionSeries.Transition> must be a direct child of <TransitionSeries>');
}

interface Placed {
  key: string | number;
  start: number;
  duration: number;
  children: ReactNode;
  enter?: Required<TransitionProps>;
  exit?: Required<TransitionProps>;
}

const DEFAULT_TIMING = linearTiming({
  durationInFrames: 15,
  easing: (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2),
});

function TransitionSeriesImpl({ children }: { children?: ReactNode }): ReactElement {
  const timeline = useTimeline();
  const config = useConfig();
  const fps = config.fps;

  const placed: Placed[] = [];
  let cursor = 0;
  let pending: Required<TransitionProps> | undefined;
  Children.forEach(children, (child, i) => {
    if (child === null || child === undefined || typeof child === 'boolean') return;
    if (isValidElement<TransitionProps>(child) && child.type === Transition) {
      const t = {
        presentation: child.props.presentation ?? fade(),
        timing: child.props.timing ?? DEFAULT_TIMING,
      };
      const last = placed[placed.length - 1];
      if (last) last.exit = t;
      pending = t;
      return;
    }
    if (isValidElement<TransitionSequenceProps>(child) && child.type === TransitionSequence) {
      const { durationInFrames, children: inner } = child.props;
      if (!(durationInFrames > 0)) {
        throw new Error('<TransitionSeries.Sequence> needs a positive durationInFrames');
      }
      // Scenes joined by a transition overlap for its duration.
      const overlap = placed.length > 0 && pending ? pending.timing.getDurationInFrames({ fps }) : 0;
      const start = Math.max(cursor - overlap, 0);
      placed.push({ key: child.key ?? i, start, duration: durationInFrames, children: inner, enter: pending });
      pending = undefined;
      cursor = start + durationInFrames;
      return;
    }
    throw new Error(
      '<TransitionSeries> only accepts <TransitionSeries.Sequence> and <TransitionSeries.Transition>',
    );
  });

  const frame = timeline.frame;
  const full = { ...config, durationInFrames: timeline.durationInFrames };
  const scenes: ReactElement[] = [];
  for (const p of placed) {
    if (frame < p.start || frame >= p.start + p.duration) continue;
    const local = frame - p.start;
    let node: ReactNode = createElement(
      TimelineContext.Provider,
      { value: { frame: local, durationInFrames: p.duration } },
      p.children,
    );
    if (p.enter) {
      const length = p.enter.timing.getDurationInFrames({ fps });
      if (local < length) {
        node = p.enter.presentation.enter(node, p.enter.timing.getProgress({ frame: local, fps }), full);
      }
    }
    if (p.exit) {
      const into = local - (p.duration - p.exit.timing.getDurationInFrames({ fps }));
      if (into >= 0) {
        node = p.exit.presentation.exit(node, p.exit.timing.getProgress({ frame: into, fps }), full);
      }
    }
    scenes.push(createElement(Fragment, { key: p.key }, node));
  }
  return createElement(Fragment, null, scenes);
}

/**
 * Scenes joined by overlapping transitions. A transition before the first scene animates
 * it in; one after the last scene animates it out.
 *
 * ```tsx
 * <TransitionSeries>
 *   <TransitionSeries.Sequence durationInFrames={90}><Intro /></TransitionSeries.Sequence>
 *   <TransitionSeries.Transition presentation={slide()} timing={springTiming()} />
 *   <TransitionSeries.Sequence durationInFrames={120}><Main /></TransitionSeries.Sequence>
 * </TransitionSeries>
 * ```
 */
export const TransitionSeries = Object.assign(TransitionSeriesImpl, {
  Sequence: TransitionSequence,
  Transition,
});
