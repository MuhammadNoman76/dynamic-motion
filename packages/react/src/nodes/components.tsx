import { createElement, type FC, type ReactElement } from 'react';
import { useConfig, useTimeline } from '../core/context.js';
import type {
  ArcProps, AudioProps, CircleProps, EllipseProps, GroupProps, HtmlProps, ImageProps, LineProps,
  MaskProps, NodeProps, Paint, PathProps, PolygonProps, RectProps, RegularPolygonProps, StarProps,
  TextProps, VideoProps,
} from './types.js';

// Native nodes are host elements of the custom renderer, so they cost nothing to render.
const host = <P,>(type: string) => type as unknown as FC<P>;

/** Groups children so they move, fade, blur and mask together. Later children are on top. */
export const Group = host<GroupProps>('dm-group');
/** A rectangle centred on its position. */
export const Rect = host<RectProps>('dm-rect');
/** A circle centred on its position. */
export const Circle = host<CircleProps>('dm-circle');
/** An ellipse centred on its position. */
export const Ellipse = host<EllipseProps>('dm-ellipse');
/** A straight line, stroked white and 4px wide by default. */
export const Line = host<LineProps>('dm-line');
/** A closed polygon through `points`. */
export const Polygon = host<PolygonProps>('dm-polygon');
/** An open polyline through `points`, stroked by default. */
export const Polyline = host<PolygonProps>('dm-polyline');
/** A regular polygon (triangle, hexagon, ...) with its first corner at the top. */
export const RegularPolygon = host<RegularPolygonProps>('dm-regular-polygon');
/** A star. */
export const Star = host<StarProps>('dm-star');
/** An open arc, stroked by default: ideal for progress rings. */
export const Arc = host<ArcProps>('dm-arc');
/** Any SVG path. */
export const Path = host<PathProps>('dm-path');
/**
 * Text with real shaping (kerning, ligatures), centred on its position by default.
 * Use `\n` for line breaks and `maxWidth` to wrap.
 */
export const Text = host<TextProps>('dm-text');
/** An image file or URL (PNG, JPEG, WebP), centred on its position. */
export const Image = host<ImageProps>('dm-image');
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
export const Mask = host<MaskProps>('dm-mask');

export interface BackgroundProps extends NodeProps {
  /** Color or gradient. Default black. */
  fill?: Paint;
}

/** A rectangle covering the whole frame: the usual first layer of a scene. */
export function Background({ fill = '#000000', ...rest }: BackgroundProps): ReactElement {
  const { width, height } = useConfig();
  return createElement('dm-rect', { x: width / 2, y: height / 2, ...rest, width, height, fill });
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
  if (!media) return null;
  const { startFrom, endAt, trimBefore, trimAfter, playbackRate, volume, muted, ...rest } = props;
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
  if (!media) return null;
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
  const { width, height, head, stylesheets, tailwind, src, children, x, y, ...rest } = props;
  let fullHead = head ?? '';
  for (const href of stylesheets ?? []) {
    fullHead += `<link rel="stylesheet" href="${href.replace(/"/g, '&quot;')}">`;
  }
  if (tailwind) fullHead += TAILWIND;
  return createElement(
    'dm-html',
    {
      ...rest,
      x: x ?? config.width / 2,
      y: y ?? config.height / 2,
      width: width ?? config.width,
      height: height ?? config.height,
      head: fullHead || undefined,
      url: src,
      frame: timeline.frame,
      fps: config.fps,
      duration: timeline.durationInFrames,
    },
    children,
  );
}
