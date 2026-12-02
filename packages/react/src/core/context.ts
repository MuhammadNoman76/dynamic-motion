import { createContext, useContext } from 'react';

/** Size and timing of the composition being rendered. */
export interface VideoConfig {
  id: string;
  width: number;
  height: number;
  fps: number;
  /** Length of the current scope: the composition, or the enclosing `<Sequence>`. */
  durationInFrames: number;
  /** The props the composition was rendered with. */
  props: Record<string, unknown>;
}

export interface Timeline {
  /** Frame in the current scope. Fractional while motion blur samples sub-frames. */
  frame: number;
  durationInFrames: number;
}

export const ConfigContext = createContext<VideoConfig | null>(null);
export const TimelineContext = createContext<Timeline | null>(null);

function outside(hook: string): never {
  throw new Error(
    `${hook}() can only be used inside a composition. Render your component through ` +
      `<Composition component={...} /> and registerRoot().`,
  );
}

/**
 * The current frame, starting at 0. Inside a `<Sequence>` it counts from the start of the
 * sequence. Everything on screen should be a function of this number.
 */
export function useCurrentFrame(): number {
  const t = useContext(TimelineContext);
  if (!t) outside('useCurrentFrame');
  return t.frame;
}

/** Size, frame rate and duration of the video (or of the enclosing `<Sequence>`). */
export function useVideoConfig(): VideoConfig {
  const config = useContext(ConfigContext);
  const t = useContext(TimelineContext);
  if (!config || !t) outside('useVideoConfig');
  return { ...config, durationInFrames: t.durationInFrames };
}

/** The current time in seconds within the current scope. */
export function useCurrentTime(): number {
  const config = useContext(ConfigContext);
  const t = useContext(TimelineContext);
  if (!config || !t) outside('useCurrentTime');
  return t.frame / config.fps;
}

export function useTimeline(): Timeline {
  const t = useContext(TimelineContext);
  if (!t) outside('useCurrentFrame');
  return t;
}

export function useConfig(): VideoConfig {
  const c = useContext(ConfigContext);
  if (!c) outside('useVideoConfig');
  return c;
}
