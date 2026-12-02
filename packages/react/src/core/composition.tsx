import type { ComponentType, ReactElement, ReactNode } from 'react';
import { webComponent } from './web.js';

/** What `calculateMetadata` may change before rendering starts. */
export interface CalculatedMetadata<P> {
  durationInFrames?: number;
  width?: number;
  height?: number;
  fps?: number;
  /** Replace the props, for example with data fetched from an API. */
  props?: P;
}

export type CalculateMetadata<P> = (options: {
  props: P;
  defaultProps: P;
  compositionId: string;
}) => CalculatedMetadata<P> | Promise<CalculatedMetadata<P>>;

export interface CompositionProps<P extends Record<string, unknown> = Record<string, unknown>> {
  /** Name used on the command line: `dmotion render src/index.tsx <id>`. */
  id: string;
  component: ComponentType<P>;
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  defaultProps?: P;
  /**
   * Derive duration, size or props from the input props before rendering, for example
   * to make the video as long as its data. May be async.
   */
  calculateMetadata?: CalculateMetadata<P>;
  /** Color behind everything. Default black; the `--transparent` flag overrides it. */
  backgroundColor?: string;
  /**
   * `native` (default): the component describes native nodes, drawn by the engine.
   * `browser`: the whole component is rendered by a real browser with react-dom, like a
   * web page. Use HTML, CSS and any npm package; this is the mode for existing Remotion
   * compositions. Sound has to stay in a native composition.
   */
  renderer?: 'native' | 'browser';
}

export interface Registered {
  id: string;
  component: ComponentType<any>;
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  defaultProps: Record<string, unknown>;
  calculateMetadata?: CalculateMetadata<any>;
  backgroundColor?: string;
}

/** Set while the root component is rendered to discover compositions. */
let collector: Registered[] | null = null;

export function collectInto(list: Registered[] | null): void {
  collector = list;
}

function check(name: string, value: number, integer: boolean): void {
  if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) {
    throw new Error(`<Composition>: ${name} must be a positive number, got ${String(value)}`);
  }
  if (integer && !Number.isInteger(value)) {
    throw new Error(`<Composition>: ${name} must be an integer, got ${value}`);
  }
}

/**
 * Declares a video: a component plus its size, frame rate and length. Render one or more
 * of these from the component you pass to `registerRoot()`.
 */
export function Composition<P extends Record<string, unknown> = Record<string, unknown>>(
  props: CompositionProps<P>,
): ReactElement | null {
  if (collector) {
    if (typeof props.id !== 'string' || !/^[\w-]+$/.test(props.id)) {
      throw new Error(
        `<Composition>: id must contain only letters, digits, "-" and "_", got ${JSON.stringify(props.id)}`,
      );
    }
    if (collector.some((c) => c.id === props.id)) {
      throw new Error(`<Composition>: duplicate id ${JSON.stringify(props.id)}`);
    }
    if (typeof props.component !== 'function' && typeof props.component !== 'object') {
      throw new Error(`<Composition id="${props.id}">: component is missing`);
    }
    check('width', props.width, true);
    check('height', props.height, true);
    check('fps', props.fps, false);
    check('durationInFrames', props.durationInFrames, true);
    collector.push({
      id: props.id,
      component:
        props.renderer === 'browser'
          ? webComponent(`composition:${props.id}`, props.component as ComponentType<any>)
          : props.component,
      width: props.width,
      height: props.height,
      fps: props.fps,
      durationInFrames: props.durationInFrames,
      defaultProps: (props.defaultProps ?? {}) as Record<string, unknown>,
      calculateMetadata: props.calculateMetadata,
      backgroundColor: props.backgroundColor,
    });
  }
  return null;
}

export type StillProps<P extends Record<string, unknown> = Record<string, unknown>> = Omit<
  CompositionProps<P>,
  'fps' | 'durationInFrames'
>;

/** A single-frame composition, for thumbnails and social cards. */
export function Still<P extends Record<string, unknown> = Record<string, unknown>>(
  props: StillProps<P>,
): ReactElement | null {
  return Composition<P>({ ...props, fps: 30, durationInFrames: 1 });
}

/** Groups compositions. Purely organisational. */
export function Folder({ children }: { name?: string; children?: ReactNode }): ReactNode {
  return children;
}
