import { createElement, type ComponentType, type FC, type ReactElement } from 'react';
import { useConfig, useTimeline } from '../core/context.js';
import { useIsWeb } from '../core/web.js';
import type {
  ArcProps, AudioProps, CircleProps, EllipseProps, GroupProps, HtmlProps, ImageProps, LineProps,
  MaskProps, NodeProps, Paint, PathProps, PolygonProps, RectProps, RegularPolygonProps, StarProps,
  TextProps, VideoProps,
} from './types.js';
import { WebGroup, WebHtml, WebImage, WebShape, WebSound, WebText, WebVideo } from './web-nodes.js';

/**
 * A node that exists on both sides: in the native renderer it is a host element of the
 * scene tree (it costs nothing to render); inside a component rendered by the browser it
 * draws itself with SVG and CSS, using the same props and coordinates.
 */
function node<P>(type: string, kind: string, web: ComponentType<any>, extra?: Record<string, unknown>): FC<P> {
  const Node = (props: P): ReactElement =>
    useIsWeb()
      ? createElement(web, extra ? { ...props, ...extra } : (props as object))
      : createElement(type, props as object);
  Node.displayName = kind.charAt(0).toUpperCase() + kind.slice(1);
  (Node as unknown as { dmKind: string }).dmKind = kind;
  return Node;
}

const shape = <P,>(type: string, kind: string) => node<P>(type, kind, WebShape, { kind });

/** Groups children so they move, fade, blur and mask together. Later children are on top. */
export const Group = node<GroupProps>('dm-group', 'group', WebGroup);
/** A rectangle centred on its position. */
export const Rect = shape<RectProps>('dm-rect', 'rect');
/** A circle centred on its position. */
export const Circle = shape<CircleProps>('dm-circle', 'circle');
/** An ellipse centred on its position. */
export const Ellipse = shape<EllipseProps>('dm-ellipse', 'ellipse');
/** A straight line, stroked white and 4px wide by default. */
export const Line = shape<LineProps>('dm-line', 'line');
/** A closed polygon through `points`. */
export const Polygon = shape<PolygonProps>('dm-polygon', 'polygon');
/** An open polyline through `points`, stroked by default. */
export const Polyline = shape<PolygonProps>('dm-polyline', 'polyline');
/** A regular polygon (triangle, hexagon, ...) with its first corner at the top. */
export const RegularPolygon = shape<RegularPolygonProps>('dm-regular-polygon', 'regularPolygon');
/** A star. */
export const Star = shape<StarProps>('dm-star', 'star');
/** An open arc, stroked by default: ideal for progress rings. */
export const Arc = shape<ArcProps>('dm-arc', 'arc');
/** Any SVG path. */
export const Path = shape<PathProps>('dm-path', 'path');
/**
 * Text with real shaping (kerning, ligatures), centred on its position by default.
 * Use `\n` for line breaks and `maxWidth` to wrap.
 */
export const Text = node<TextProps>('dm-text', 'text', WebText);
/** An image file or URL (PNG, JPEG, WebP), centred on its position. */
export const Image = node<ImageProps>('dm-image', 'image', WebImage);
/** Same as `Image`, named like Remotion's component. */
export const Img = Image;
/**
 * Inside a `<Group>`: shows the group's other children only where the mask's shapes are.
 *
 * ```tsx
 * <Group>
 *   <Mask><Circle x={960} y={540} radius={300} /></Mask>
 *   <Image src="photo.jpg" x={960} y={540} />
 * </Group>
 * ```
 */
export const Mask = node<MaskProps>('dm-mask', 'mask', () => null);

export interface BackgroundProps extends NodeProps {
  /** Color or gradient. Default black. */
  fill?: Paint;
}

/** A rectangle covering the whole frame: the usual first layer of a scene. */
export function Background({ fill = '#000000', ...rest }: BackgroundProps): ReactElement {
  const { width, height } = useConfig();
  return createElement(Rect, { x: width / 2, y: height / 2, ...rest, width, height, fill });
}

/** Timing shared by `<Video>` and `<Audio>`: where in the source this frame is. */
function useMedia(props: VideoProps | AudioProps): { time: number; volume: number; rate: number } | null {
  const { frame } = useTimeline();
  const { fps } = useConfig();
  const rate = props.playbackRate ?? 1;
  if (!(rate > 0)) throw new Error('playbackRate must be positive');
  const start = props.startFrom ?? props.trimBefore ?? 0;
  const end = props.endAt ?? props.trimAfter;
  const mediaFrame = start + frame * rate;
  if (frame < 0 || (end !== undefined && mediaFrame >= end)) return null;
  const volume = props.muted
    ? 0
    : typeof props.volume === 'function'
      ? props.volume(frame)
      : (props.volume ?? 1);
  if (typeof volume !== 'number' || Number.isNaN(volume)) {
    throw new Error(`volume must be a number, got ${String(volume)}`);
  }
  return { time: mediaFrame / fps, volume: Math.max(0, volume), rate };
}

/**
 * A video clip that plays in sync with the timeline, centred on its position. Its own
 * soundtrack is part of the export; use `volume` or `muted` to control it.
 */
export function Video(props: VideoProps): ReactElement | null {
  const media = useMedia(props);
  const web = useIsWeb();
  if (!media) return null;
  const { startFrom, endAt, trimBefore, trimAfter, playbackRate, volume, muted, ...rest } = props;
  if (web) return createElement(WebVideo, { ...rest, ...media });
  return createElement('dm-video', {
    ...rest,
    time: media.time,
    volume: media.volume,
    playbackRate: media.rate,
  });
}

/** Same as `Video`, named like Remotion's component. */
export const OffthreadVideo = Video;

/**
 * A sound that plays in sync with the timeline. Place it in a `<Sequence>` to position it
 * and pass a function as `volume` to automate it.
 */
export function Audio(props: AudioProps): ReactElement | null {
  const media = useMedia(props);
  const web = useIsWeb();
  if (!media) return null;
  if (web) return media.volume > 0 ? createElement(WebSound, { src: props.src, ...media }) : null;
  return createElement('dm-audio', {
    src: props.src,
    time: media.time,
    volume: media.volume,
    playbackRate: media.rate,
  });
}

const TAILWIND = '<script src="https://cdn.jsdelivr.net/npm/@tailwindcss/browser@4"></script>';

/**
 * A layer rendered by a real browser engine: flexbox, grid, web fonts, SVG, emoji,
 * right-to-left text, anything CSS can do. Children are ordinary HTML elements. The
 * layer is composited like any other node, so it can be moved, masked, blurred and
 * blended, and everything around it still renders natively.
 *
 * CSS animations inside follow the timeline automatically.
 */
export function Html(props: HtmlProps): ReactElement {
  const config = useConfig();
  const timeline = useTimeline();
  const web = useIsWeb();
  const { width, height, head, stylesheets, tailwind, src, children, x, y, ...rest } = props;
  const placed = {
    ...rest,
    x: x ?? config.width / 2,
    y: y ?? config.height / 2,
    width: width ?? config.width,
    height: height ?? config.height,
    url: src,
  };
  if (web) return createElement(WebHtml, placed, children);
  let fullHead = head ?? '';
  for (const href of stylesheets ?? []) {
    fullHead += `<link rel="stylesheet" href="${href.replace(/"/g, '&quot;')}">`;
  }
  if (tailwind) fullHead += TAILWIND;
  return createElement(
    'dm-html',
    {
      ...placed,
      head: fullHead || undefined,
      frame: timeline.frame,
      fps: config.fps,
      duration: timeline.durationInFrames,
    },
    children,
  );
}
