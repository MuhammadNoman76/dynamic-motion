import {
  Children,
  Fragment,
  createElement,
  isValidElement,
  type ReactElement,
  type ReactNode,
} from 'react';
import { TimelineContext, useTimeline } from './context.js';

export interface SequenceProps {
  /** Frame (in the parent scope) at which the children appear. Default 0. */
  from?: number;
  /** How long the children stay. Default: until the parent scope ends. */
  durationInFrames?: number;
  /** A label for humans; has no effect on the output. */
  name?: string;
  children?: ReactNode;
}

/**
 * Show children during `[from, from + durationInFrames)`. Inside, `useCurrentFrame()`
 * starts at 0, so components do not need to know when they appear.
 */
export function Sequence({ from = 0, durationInFrames, children }: SequenceProps): ReactElement | null {
  const parent = useTimeline();
  const frame = parent.frame - from;
  const duration = Math.min(
    durationInFrames ?? Infinity,
    Math.max(parent.durationInFrames - from, 0),
  );
  if (frame < 0 || frame >= duration) return null;
  return createElement(
    TimelineContext.Provider,
    { value: { frame, durationInFrames: duration } },
    children,
  );
}

export interface SeriesSequenceProps {
  durationInFrames: number;
  /** Shift this item (and everything after it) by this many frames; negative overlaps. */
  offset?: number;
  name?: string;
  children?: ReactNode;
}

function SeriesSequence(_props: SeriesSequenceProps): ReactElement | null {
  throw new Error('<Series.Sequence> must be a direct child of <Series>');
}

function SeriesImpl({ children }: { children?: ReactNode }): ReactElement {
  let cursor = 0;
  const items: ReactElement[] = [];
  Children.forEach(children, (child, i) => {
    if (child === null || child === undefined || typeof child === 'boolean') return;
    if (!isValidElement<SeriesSequenceProps>(child) || child.type !== SeriesSequence) {
      throw new Error('<Series> only accepts <Series.Sequence> children');
    }
    const { durationInFrames, offset = 0, children: inner, name } = child.props;
    if (!(durationInFrames > 0)) {
      throw new Error('<Series.Sequence> needs a positive durationInFrames');
    }
    const from = cursor + offset;
    items.push(
      createElement(Sequence, { key: child.key ?? i, from, durationInFrames, name }, inner),
    );
    cursor = from + durationInFrames;
  });
  return createElement(Fragment, null, items);
}

/** Play `<Series.Sequence>` children one after another. */
export const Series = Object.assign(SeriesImpl, { Sequence: SeriesSequence });

export interface LoopProps {
  /** Length of one repetition in frames. */
  durationInFrames: number;
  /** Number of repetitions. Default: forever. */
  times?: number;
  children?: ReactNode;
}

/** Repeat children every `durationInFrames` frames. */
export function Loop({ durationInFrames, times = Infinity, children }: LoopProps): ReactElement | null {
  const parent = useTimeline();
  if (!(durationInFrames > 0)) throw new Error('<Loop> needs a positive durationInFrames');
  const iteration = Math.floor(parent.frame / durationInFrames);
  if (parent.frame < 0 || iteration >= times) return null;
  const frame = parent.frame - iteration * durationInFrames;
  return createElement(TimelineContext.Provider, { value: { frame, durationInFrames } }, children);
}

export interface FreezeProps {
  /** The frame the children are frozen at. */
  frame: number;
  children?: ReactNode;
}

/** Render children as they look at one fixed frame. */
export function Freeze({ frame, children }: FreezeProps): ReactElement {
  const parent = useTimeline();
  return createElement(
    TimelineContext.Provider,
    { value: { frame, durationInFrames: parent.durationInFrames } },
    children,
  );
}

export interface SpeedProps {
  /** `2` plays the children twice as fast, `0.5` in slow motion. */
  rate: number;
  children?: ReactNode;
}

/** Speed the children's timeline up or down. Sounds and video clips inside follow. */
export function Speed({ rate, children }: SpeedProps): ReactElement {
  const parent = useTimeline();
  if (!(rate > 0)) throw new Error('<Speed> needs a positive rate');
  return createElement(
    TimelineContext.Provider,
    { value: { frame: parent.frame * rate, durationInFrames: parent.durationInFrames * rate } },
    children,
  );
}
