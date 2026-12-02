import {
  createContext,
  createElement,
  useContext,
  type CSSProperties,
  type ComponentType,
  type FC,
  type HTMLAttributes,
  type ReactElement,
  type ReactNode,
} from 'react';
import type { NodeProps } from '../nodes/types.js';
import { collectSounds } from '../nodes/web-nodes.js';
import { ConfigContext, TimelineContext, useConfig, useTimeline } from './context.js';
import { env, inBrowser, whenSettled } from './env.js';

/** Where a web component sits in the frame, and how it is composited. */
export interface WebLayerProps extends NodeProps {
  /** Viewport width in CSS pixels. Default: the composition width. */
  width?: number;
  /** Viewport height in CSS pixels. Default: the composition height. */
  height?: number;
  /** Corner radius. */
  radius?: number;
  /**
   * `false` if the component looks the same on every frame: it is then captured once
   * instead of once per frame.
   */
  animated?: boolean;
  /**
   * `true` if nothing inside plays sound. The exporter then skips asking the browser
   * which sounds the component declares on each frame.
   */
  silent?: boolean;
}

const registry = new Map<string, ComponentType<any>>();

/** True while rendering inside the browser page of a web layer. */
const InsideWeb = createContext(false);

/** Whether the calling component is being rendered by a real browser. */
export function useIsWeb(): boolean {
  return useContext(InsideWeb);
}

export function webComponentNames(): string[] {
  return [...registry.keys()];
}

/**
 * Make a component render in a real browser, with react-dom: the whole DOM, canvas and
 * WebGL are available and any npm package works. The result is used like any other
 * component and becomes a layer of the frame (the full frame by default), composited
 * with the native layers around it.
 *
 * ```tsx
 * const Chart = webComponent('Chart', ({ values }: { values: number[] }) => {
 *   const frame = useCurrentFrame();
 *   return <ResponsiveContainer>...</ResponsiveContainer>;   // any React library
 * });
 *
 * <Chart values={[3, 5, 8]} layer={{ width: 900, height: 500, x: 960, y: 600 }} />
 * ```
 *
 * `name` identifies the component across the two bundles and must be unique. Props are
 * sent to the browser as JSON, so pass data, not functions or elements. Inside,
 * `useCurrentFrame`, `useVideoConfig`, `Sequence`, `interpolate`, `spring` and
 * `delayRender` work as usual, and time-based libraries follow the timeline because the
 * page's clock is the video's clock. The native nodes (`<Rect>`, `<Text>`, `<Group>`, ...)
 * work inside too, drawn by the browser, and `<Audio>` and `<Video>` placed inside are
 * part of the soundtrack.
 */
export function webComponent<P extends object>(
  name: string,
  component: ComponentType<P>,
  options: { /** The component never plays sound; see `WebLayerProps.silent`. */ silent?: boolean } = {},
): FC<P & { layer?: WebLayerProps }> {
  if (typeof name !== 'string' || name === '') {
    throw new Error('webComponent(name, component): name must be a non-empty string');
  }
  registry.set(name, component);

  function WebLayer(all: P & { layer?: WebLayerProps }): ReactElement {
    const inside = useContext(InsideWeb);
    const config = useConfig();
    const timeline = useTimeline();
    const { layer, ...props } = all;
    // Already in the browser (a web component used by another one): render in place.
    if (inside) return createElement(component, props as unknown as P);
    const { width, height, x, y, animated, silent, ...node } = layer ?? {};
    return createElement('dm-html', {
      ...node,
      x: x ?? config.width / 2,
      y: y ?? config.height / 2,
      width: width ?? config.width,
      height: height ?? config.height,
      url: env().webPage ?? `web:${name}`,
      frame: timeline.frame,
      fps: config.fps,
      duration: timeline.durationInFrames,
      animated: animated ?? true,
      sound: !(silent ?? options.silent ?? false),
      pageProps: { component: name, props, composition: config.id },
    });
  }
  WebLayer.displayName = `Web(${name})`;
  return WebLayer;
}

export interface AbsoluteFillProps extends HTMLAttributes<HTMLDivElement> {
  children?: ReactNode;
}

/**
 * A `<div>` that covers its container and stacks its children, like Remotion's
 * `AbsoluteFill`. For use inside web components and `<Html>` layers.
 */
export function AbsoluteFill({ style, ...rest }: AbsoluteFillProps): ReactElement {
  const base: CSSProperties = {
    position: 'absolute',
    top: 0,
    left: 0,
    right: 0,
    bottom: 0,
    width: '100%',
    height: '100%',
    display: 'flex',
    flexDirection: 'column',
  };
  return createElement('div', { ...rest, style: { ...base, ...style } });
}

/** What the browser page of a web layer receives for a frame (see `dm-html`). */
interface FrameInfo {
  frame: number;
  fps: number;
  durationInFrames: number;
  width: number;
  height: number;
  props: { component?: string; props?: Record<string, unknown>; composition?: string };
  /** `<Audio>` and `<Video>` sounds the page declares for this frame. */
  sounds: unknown[];
  waitUntil(promise: Promise<unknown>): void;
  fail(message: unknown): void;
}

interface DomRoot {
  render(node: ReactNode): void;
}

/**
 * Entry point of the browser bundle the worker builds for web components. Renders the
 * requested component with react-dom every time the renderer moves to a new frame.
 * Projects never call this themselves.
 */
export function startWebRuntime(dom: {
  createRoot(el: Element, options?: Record<string, unknown>): DomRoot;
  flushSync(fn: () => void): void;
}): void {
  if (!inBrowser()) return;
  const host = document.getElementById('dmotion-root') ?? document.body;
  const mounted = new Map<string, { el: HTMLElement; root: DomRoot }>();

  window.addEventListener('dmotion:frame', (event) => {
    const info = (event as CustomEvent<FrameInfo>).detail;
    const request = info.props ?? {};
    const name = request.component;
    if (!name) return;
    const component = registry.get(name);
    if (!component) {
      info.fail(
        `Unknown web component "${name}". Web components must be created with ` +
          `webComponent() at module level so both bundles know them. Known: ` +
          `${[...registry.keys()].join(', ') || '(none)'}`,
      );
      return;
    }
    // One React root per component keeps its state (a WebGL scene, loaded data) alive
    // from frame to frame; only the one being captured is visible.
    let entry = mounted.get(name);
    if (!entry) {
      const el = document.createElement('div');
      el.style.cssText = 'position:absolute;inset:0;overflow:hidden';
      host.appendChild(el);
      const report = (error: unknown) =>
        info.fail(error instanceof Error ? `${name}: ${error.message}` : `${name}: ${String(error)}`);
      entry = { el, root: dom.createRoot(el, { onUncaughtError: report }) };
      mounted.set(name, entry);
    }
    for (const [other, m] of mounted) m.el.style.display = other === name ? 'block' : 'none';

    const props = request.props ?? {};
    try {
      dom.flushSync(() => {
        entry.root.render(
          createElement(
            InsideWeb.Provider,
            { value: true },
            createElement(
              ConfigContext.Provider,
              {
                value: {
                  id: request.composition ?? name,
                  width: info.width,
                  height: info.height,
                  fps: info.fps,
                  durationInFrames: info.durationInFrames,
                  props,
                },
              },
              createElement(
                TimelineContext.Provider,
                { value: { frame: info.frame, durationInFrames: info.durationInFrames } },
                createElement(component, props),
              ),
            ),
          ),
        );
      });
    } catch (error) {
      info.fail(error instanceof Error ? `${name}: ${error.message}` : `${name}: ${String(error)}`);
      return;
    }
    // Hold the frame while the component loads data or libraries, then report the sounds
    // it declares so they end up in the soundtrack.
    const root = entry.el;
    info.waitUntil(
      whenSettled().then(() => {
        info.sounds = collectSounds(root);
      }),
    );
  });
}
