import { createElement, type ComponentType } from 'react';
import { collectInto, type Registered } from './core/composition.js';
import { ConfigContext, TimelineContext, type VideoConfig } from './core/context.js';
import { env } from './core/env.js';
import { webComponentNames } from './core/web.js';
import { Root } from './render/reconciler.js';
import { serialize } from './render/serialize.js';
import type { WireNode } from './render/tree.js';

/** How long a `delayRender` handle may stay open before the frame fails. */
const DELAY_TIMEOUT_MS = 30_000;

export interface CompositionInfo {
  id: string;
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  defaultProps: Record<string, unknown>;
  background?: string;
}

export interface ResolvedMeta {
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  props: Record<string, unknown>;
}

interface Session {
  reg: Registered;
  props: Record<string, unknown>;
  config: VideoConfig;
  root: Root;
}

let rootComponent: ComponentType | null = null;
let registry: Registered[] | null = null;
const sessions = new Map<string, Session>();

function registered(): Registered[] {
  if (!rootComponent) {
    throw new Error(
      'No root component. Call registerRoot(Root) in your entry file, where Root renders ' +
        'one or more <Composition> elements.',
    );
  }
  if (!registry) {
    const list: Registered[] = [];
    const root = new Root();
    collectInto(list);
    try {
      root.render(createElement(rootComponent));
    } finally {
      collectInto(null);
      root.unmount();
    }
    registry = list;
  }
  return registry;
}

function find(id: string): Registered {
  const reg = registered().find((c) => c.id === id);
  if (!reg) {
    throw new Error(
      `No composition "${id}". Available: ${registered().map((c) => c.id).join(', ') || '(none)'}`,
    );
  }
  return reg;
}

function positive(name: string, value: unknown, id: string): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) {
    throw new Error(`Composition "${id}": ${name} must be a positive number, got ${String(value)}`);
  }
  return value;
}

function checkFrame(frame: unknown): asserts frame is number {
  if (typeof frame !== 'number' || !Number.isFinite(frame)) {
    throw new TypeError(`frame must be a finite number, got ${String(frame)}`);
  }
}

/** Wait until every `delayRender` handle is released, applying state updates as they land. */
async function settle(root: Root): Promise<void> {
  const e = env();
  for (let round = 0; e.pending.size > 0 && round < 1000; round++) {
    let timer: ReturnType<typeof setTimeout> | undefined;
    await new Promise<void>((resolve, reject) => {
      e.onSettled = resolve;
      timer = setTimeout(() => {
        const labels = [...e.pending.values()].join(', ');
        e.pending.clear();
        reject(new Error(`delayRender was not continued within ${DELAY_TIMEOUT_MS / 1000} s: ${labels}`));
      }, DELAY_TIMEOUT_MS);
    }).finally(() => {
      clearTimeout(timer);
      e.onSettled = null;
    });
    if (e.cancelled) {
      const error = e.cancelled;
      e.cancelled = null;
      throw error;
    }
    // Let promise callbacks that ran alongside continueRender schedule their updates.
    await Promise.resolve();
    root.flush();
  }
}

/** The protocol the worker script drives. Installed on `globalThis` by `registerRoot`. */
export const runtime = {
  compositions(): CompositionInfo[] {
    return registered().map((c) => ({
      id: c.id,
      width: c.width,
      height: c.height,
      fps: c.fps,
      durationInFrames: c.durationInFrames,
      defaultProps: c.defaultProps,
      ...(c.backgroundColor ? { background: c.backgroundColor } : {}),
    }));
  },

  /** Names of the components that run in a browser; the worker bundles for it if any. */
  webComponents(): string[] {
    registered();
    return webComponentNames();
  },

  fonts() {
    const e = env();
    return { files: [...e.fontFiles], google: e.googleFonts.map((f) => ({ ...f })) };
  },

  async resolve(id: string, inputProps: Record<string, unknown> | null): Promise<ResolvedMeta> {
    const reg = find(id);
    let props = { ...reg.defaultProps, ...(inputProps ?? {}) };
    const meta = {
      width: reg.width,
      height: reg.height,
      fps: reg.fps,
      durationInFrames: reg.durationInFrames,
    };
    if (reg.calculateMetadata) {
      const calculated = await reg.calculateMetadata({
        props,
        defaultProps: reg.defaultProps,
        compositionId: id,
      });
      if (calculated && typeof calculated === 'object') {
        if (calculated.props !== undefined) props = calculated.props;
        for (const key of ['width', 'height', 'fps', 'durationInFrames'] as const) {
          if (calculated[key] !== undefined) meta[key] = calculated[key]!;
        }
      }
    }
    return {
      width: Math.round(positive('width', meta.width, id)),
      height: Math.round(positive('height', meta.height, id)),
      fps: positive('fps', meta.fps, id),
      durationInFrames: Math.round(positive('durationInFrames', meta.durationInFrames, id)),
      props,
    };
  },

  bind(key: string, id: string, props: Record<string, unknown>, meta: Omit<ResolvedMeta, 'props'>): void {
    const reg = find(id);
    sessions.get(key)?.root.unmount();
    env().inputProps = props;
    sessions.set(key, {
      reg,
      props,
      config: { id, ...meta, props },
      root: new Root(),
    });
  },

  async frame(key: string, frame: number): Promise<WireNode> {
    const s = sessions.get(key);
    if (!s) throw new Error(`Unknown composition binding ${key}`);
    checkFrame(frame);
    const element = createElement(
      ConfigContext.Provider,
      { value: s.config },
      createElement(
        TimelineContext.Provider,
        { value: { frame, durationInFrames: s.config.durationInFrames } },
        createElement(s.reg.component, s.props),
      ),
    );
    try {
      s.root.render(element);
      await settle(s.root);
      return serialize(s.root.container.children);
    } catch (error) {
      // Start from a clean tree next time; a failed render leaves React unmounted.
      s.root.unmount();
      s.root = new Root();
      env().pending.clear();
      throw error;
    }
  },

  /** Forget everything (before a rebuilt bundle is loaded). */
  reset(): void {
    for (const s of sessions.values()) s.root.unmount();
    sessions.clear();
    registry = null;
    rootComponent = null;
  },
};

export type Runtime = typeof runtime;

/**
 * Register the component that declares the project's compositions. Call it once, in the
 * entry file:
 *
 * ```tsx
 * registerRoot(() => (
 *   <Composition id="Main" component={Main} width={1920} height={1080} fps={30} durationInFrames={150} />
 * ));
 * ```
 */
export function registerRoot(component: ComponentType): void {
  rootComponent = component;
  registry = null;
  (globalThis as Record<string, unknown>).__DMOTION_RUNTIME__ = runtime;
}

/**
 * Evaluate one frame of a composition and return its scene description. Useful in tests:
 * no renderer, no files, just the tree your components produce.
 */
export async function renderFrame<P extends Record<string, unknown>>(
  component: ComponentType<P>,
  options: {
    frame: number;
    width?: number;
    height?: number;
    fps?: number;
    durationInFrames?: number;
    props?: P;
  },
): Promise<WireNode> {
  const config: VideoConfig = {
    id: 'test',
    width: options.width ?? 1920,
    height: options.height ?? 1080,
    fps: options.fps ?? 30,
    durationInFrames: options.durationInFrames ?? 300,
    props: (options.props ?? {}) as Record<string, unknown>,
  };
  checkFrame(options.frame);
  const root = new Root();
  try {
    root.render(
      createElement(
        ConfigContext.Provider,
        { value: config },
        createElement(
          TimelineContext.Provider,
          { value: { frame: options.frame, durationInFrames: config.durationInFrames } },
          createElement(component as ComponentType<any>, options.props ?? {}),
        ),
      ),
    );
    await settle(root);
    return serialize(root.container.children);
  } finally {
    root.unmount();
  }
}
