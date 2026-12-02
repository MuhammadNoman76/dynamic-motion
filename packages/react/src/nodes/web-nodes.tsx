/**
 * Browser versions of the native nodes. Inside a component rendered by the browser,
 * `<Rect>`, `<Text>`, `<Group>` and friends draw themselves with SVG and CSS, using the
 * same props and the same coordinates as in the native renderer, so a component can be
 * written once and used on both sides. The result is close to the native picture but not
 * pixel-identical: text is shaped by the browser, and sweep gradients and arbitrary
 * masks have no CSS equivalent.
 */
import {
  Children,
  createElement as h,
  isValidElement,
  useId,
  useLayoutEffect,
  useRef,
  type CSSProperties,
  type ReactElement,
  type ReactNode,
} from 'react';
import { cancelRender, continueRender, delayRender, resolveAsset } from '../core/env.js';
import type { Gradient, GlyphStyle, NodeProps, Paint, Shadow } from './types.js';

export const ANCHORS: Record<string, [number, number]> = {
  center: [0.5, 0.5],
  top: [0.5, 0],
  bottom: [0.5, 1],
  left: [0, 0.5],
  right: [1, 0.5],
  'top-left': [0, 0],
  'top-right': [1, 0],
  'bottom-left': [0, 1],
  'bottom-right': [1, 1],
};

const BLEND: Record<string, string> = {
  add: 'plus-lighter',
  colorDodge: 'color-dodge',
  colorBurn: 'color-burn',
  hardLight: 'hard-light',
  softLight: 'soft-light',
};

type Props = Record<string, any>;

function anchorOf(p: Props, fallback: [number, number]): [number, number] {
  const a = typeof p.anchor === 'string' ? ANCHORS[p.anchor] : p.anchor;
  return Array.isArray(a) ? [a[0], a[1]] : fallback;
}

/** Position, transform and compositing of a node: an absolutely placed box at its `x, y`. */
function box(p: NodeProps, pivot?: readonly [number, number]): CSSProperties {
  const pair = Array.isArray(p.scale) ? (p.scale as readonly number[]) : null;
  const uniform = typeof p.scale === 'number' ? p.scale : 1;
  const sx = (pair ? pair[0]! : uniform) * (p.scaleX ?? 1);
  const sy = (pair ? pair[1]! : uniform) * (p.scaleY ?? 1);
  const [px, py] = pivot ?? [0, 0];
  const transform = [`translate(${(p.x ?? 0) - px}px, ${(p.y ?? 0) - py}px)`];
  if (p.rotation) transform.push(`rotate(${p.rotation}deg)`);
  if (p.skewX || p.skewY) transform.push(`skew(${p.skewX ?? 0}deg, ${p.skewY ?? 0}deg)`);
  if (sx !== 1 || sy !== 1) transform.push(`scale(${sx}, ${sy})`);

  const filter: string[] = [];
  if (typeof p.brightness === 'number') filter.push(`brightness(${p.brightness})`);
  if (typeof p.contrast === 'number') filter.push(`contrast(${p.contrast})`);
  if (typeof p.saturate === 'number') filter.push(`saturate(${p.saturate})`);
  if (typeof p.grayscale === 'number') filter.push(`grayscale(${p.grayscale})`);
  if (typeof p.hueRotate === 'number') filter.push(`hue-rotate(${p.hueRotate}deg)`);
  if (typeof p.invert === 'number') filter.push(`invert(${p.invert})`);
  if (typeof p.blur === 'number' && p.blur > 0) filter.push(`blur(${p.blur}px)`);
  const shadows = p.shadow ? ((Array.isArray(p.shadow) ? p.shadow : [p.shadow]) as Shadow[]) : [];
  for (const s of shadows) {
    filter.push(`drop-shadow(${s.x ?? 0}px ${s.y ?? 0}px ${s.blur ?? 0}px ${s.color ?? '#00000080'})`);
  }
  if (p.glow) filter.push(`drop-shadow(0 0 ${p.glow.radius}px ${p.glow.color})`);

  return {
    position: 'absolute',
    left: 0,
    top: 0,
    transform: transform.join(' '),
    transformOrigin: `${px}px ${py}px`,
    opacity: p.opacity,
    mixBlendMode: p.blend && p.blend !== 'normal' ? ((BLEND[p.blend] ?? kebab(p.blend)) as any) : undefined,
    filter: filter.length > 0 ? filter.join(' ') : undefined,
  };
}

const kebab = (s: string) => s.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);

function stops(g: { colors?: string[]; stops?: [number, string][] }): ReactElement[] {
  const list: [number, string][] =
    g.stops ?? (g.colors ?? []).map((c, i, all) => [all.length > 1 ? i / (all.length - 1) : 0, c]);
  return list.map(([offset, color], i) => h('stop', { key: i, offset, stopColor: color }));
}

/** An SVG paint: the attribute value plus the gradient definition it may refer to. */
function svgPaint(paint: Paint | null | undefined, id: string, fallback: string): [string, ReactNode] {
  if (paint === null || paint === 'none') return ['none', null];
  if (paint === undefined) return [fallback, null];
  if (typeof paint === 'string') return [paint, null];
  const g = paint as Gradient;
  if ('linear' in g) {
    const l = g.linear;
    let [x1, y1, x2, y2] = [0.5, 1, 0.5, 0];
    if (l.from && l.to) [x1, y1, x2, y2] = [l.from[0], l.from[1], l.to[0], l.to[1]];
    else {
      // CSS angles: 0 points up, 90 to the right.
      const a = ((l.angle ?? 180) * Math.PI) / 180;
      const [dx, dy] = [Math.sin(a) / 2, -Math.cos(a) / 2];
      [x1, y1, x2, y2] = [0.5 - dx, 0.5 - dy, 0.5 + dx, 0.5 + dy];
    }
    return [`url(#${id})`, h('linearGradient', { id, x1, y1, x2, y2 }, stops(l))];
  }
  if ('radial' in g) {
    const r = g.radial;
    const [cx, cy] = r.center ?? [0.5, 0.5];
    return [`url(#${id})`, h('radialGradient', { id, cx, cy, r: r.radius ?? 0.5 }, stops(r))];
  }
  // Sweep gradients have no SVG paint server; use the first color.
  const first = g.sweep.stops?.[0]?.[1] ?? g.sweep.colors?.[0] ?? fallback;
  return [first, null];
}

function polar(radius: number, degrees: number): [number, number] {
  const a = ((degrees - 90) * Math.PI) / 180;
  return [Math.cos(a) * radius, Math.sin(a) * radius];
}

/** The SVG element of a shape, centred on the origin like its native counterpart. */
function geometry(kind: string, p: Props): { tag: string; attrs: Props; size?: [number, number]; stroked?: number } {
  switch (kind) {
    case 'rect':
      return {
        tag: 'rect',
        attrs: { x: -p.width / 2, y: -p.height / 2, width: p.width, height: p.height, rx: p.radius || undefined },
        size: [p.width, p.height],
      };
    case 'circle':
      return { tag: 'circle', attrs: { r: p.radius }, size: [p.radius * 2, p.radius * 2] };
    case 'ellipse':
      return { tag: 'ellipse', attrs: { rx: p.width / 2, ry: p.height / 2 }, size: [p.width, p.height] };
    case 'line':
      return { tag: 'line', attrs: { x1: p.x1 ?? 0, y1: p.y1 ?? 0, x2: p.x2, y2: p.y2 }, stroked: 4 };
    case 'polygon':
    case 'polyline':
      return {
        tag: kind,
        attrs: { points: (p.points as number[][]).map((pt) => pt.join(',')).join(' ') },
        stroked: kind === 'polyline' ? 4 : undefined,
      };
    case 'regularPolygon': {
      const n = Math.max(3, Math.round(p.sides));
      const pts = Array.from({ length: n }, (_, i) => polar(p.radius, (i * 360) / n).join(','));
      return { tag: 'polygon', attrs: { points: pts.join(' ') } };
    }
    case 'star': {
      const n = Math.max(2, Math.round(p.points ?? 5)) * 2;
      const inner = p.innerRadius ?? p.outerRadius / 2;
      const pts = Array.from({ length: n }, (_, i) =>
        polar(i % 2 === 0 ? p.outerRadius : inner, (i * 360) / n).join(','),
      );
      return { tag: 'polygon', attrs: { points: pts.join(' ') } };
    }
    case 'arc': {
      const start = p.startAngle ?? 0;
      const sweep = Math.max(-360, Math.min(360, p.sweep ?? 360));
      const [x0, y0] = polar(p.radius, start);
      // A full circle needs two arcs; an SVG arc cannot end where it starts.
      const parts = Math.abs(sweep) >= 359.999 ? [sweep / 2, sweep] : [sweep];
      let d = `M ${x0} ${y0}`;
      let from = 0;
      for (const to of parts) {
        const [x, y] = polar(p.radius, start + to);
        d += ` A ${p.radius} ${p.radius} 0 ${Math.abs(to - from) > 180 ? 1 : 0} ${sweep >= 0 ? 1 : 0} ${x} ${y}`;
        from = to;
      }
      return { tag: 'path', attrs: { d }, stroked: 8 };
    }
    default:
      return { tag: 'path', attrs: { d: p.d } };
  }
}

export function WebShape({ kind, ...p }: Props): ReactElement | null {
  const id = useId().replace(/[^A-Za-z0-9_-]/g, '');
  if (p.visible === false) return null;
  const shape = geometry(kind, p);
  const [fill, fillDef] = svgPaint(p.fill, `${id}f`, shape.stroked ? 'none' : '#ffffff');
  const [stroke, strokeDef] = svgPaint(p.stroke, `${id}s`, shape.stroked ? '#ffffff' : 'none');
  const attrs: Props = {
    ...shape.attrs,
    fill,
    stroke,
    strokeWidth: stroke === 'none' ? undefined : (p.strokeWidth ?? shape.stroked ?? 1),
    strokeLinecap: p.lineCap ?? 'round',
    strokeLinejoin: p.lineJoin ?? 'miter',
    strokeMiterlimit: p.miterLimit,
    strokeDasharray: p.dash ? (p.dash as number[]).join(' ') : undefined,
    strokeDashoffset: p.dashOffset,
  };
  if (p.trimStart !== undefined || p.trimEnd !== undefined) {
    const from = p.trimStart ?? 0;
    const to = p.trimEnd ?? 1;
    attrs.pathLength = 1;
    attrs.strokeDasharray = `${Math.max(to - from, 0)} 2`;
    attrs.strokeDashoffset = -(from + (p.trimOffset ?? 0));
    if (to - from <= 0) attrs.stroke = 'none';
  }
  // A relative anchor moves the shape so that point of its box sits on `x, y`.
  const [ax, ay] = anchorOf(p, [0.5, 0.5]);
  const [w, hgt] = shape.size ?? [0, 0];
  const shift = `translate(${-(ax - 0.5) * w} ${-(ay - 0.5) * hgt})`;
  return h(
    'div',
    { style: box(p, p.pivot) },
    h(
      'svg',
      { width: 1, height: 1, style: { position: 'absolute', left: 0, top: 0, overflow: 'visible' } },
      fillDef || strokeDef ? h('defs', null, fillDef, strokeDef) : null,
      h('g', { transform: shift }, h(shape.tag, attrs)),
    ),
  );
}

/** CSS for the clip of a `<Mask>` holding one rectangle or circle, in the group's space. */
function clipFor(mask: ReactElement<Props>): string | undefined {
  const shapes = Children.toArray(mask.props.children).filter(isValidElement) as ReactElement<Props>[];
  const shape = shapes.length === 1 ? shapes[0]! : undefined;
  const kind = shape && (shape.type as any).dmKind;
  if (!shape || mask.props.mode) return undefined;
  const p = shape.props;
  if (kind === 'circle') return `circle(${p.radius}px at ${p.x ?? 0}px ${p.y ?? 0}px)`;
  if (kind === 'rect') {
    const [ax, ay] = anchorOf(p, [0.5, 0.5]);
    const left = (p.x ?? 0) - ax * p.width;
    const top = (p.y ?? 0) - ay * p.height;
    const [r, b] = [left + p.width, top + p.height];
    return `polygon(${left}px ${top}px, ${r}px ${top}px, ${r}px ${b}px, ${left}px ${b}px)`;
  }
  return undefined;
}

let warnedMask = false;

export function WebGroup(p: Props): ReactElement | null {
  if (p.visible === false) return null;
  const children: ReactNode[] = [];
  let clipPath: string | undefined;
  Children.forEach(p.children, (child) => {
    if (isValidElement<Props>(child) && (child.type as any).dmKind === 'mask') {
      clipPath = clipFor(child);
      if (!clipPath && !warnedMask) {
        warnedMask = true;
        console.warn(
          '<Mask>: in a browser-rendered component only a single <Rect> or <Circle> mask ' +
            'in the default mode is supported; this mask is ignored.',
        );
      }
    } else {
      children.push(child);
    }
  });
  const style = box(p, p.pivot);
  return h('div', { style }, clipPath ? h('div', { style: { position: 'absolute', left: 0, top: 0, clipPath } }, ...children) : children);
}

/** A box whose anchor point (relative to its own size) sits on the node's position. */
function anchored(p: Props, fallback: [number, number], inner: CSSProperties, ...children: ReactNode[]): ReactElement {
  const [ax, ay] = anchorOf(p, fallback);
  return h(
    'div',
    { style: box(p, p.pivot) },
    h(
      'div',
      { style: { position: 'absolute', left: 0, top: 0, transform: `translate(${-ax * 100}%, ${-ay * 100}%)`, ...inner } },
      ...children,
    ),
  );
}

function textOf(children: ReactNode): string {
  let s = '';
  Children.forEach(children, (c) => {
    if (typeof c === 'string' || typeof c === 'number') s += String(c);
  });
  return s;
}

export function WebText(p: Props): ReactElement | null {
  if (p.visible === false) return null;
  const text: string = typeof p.text === 'string' ? p.text : textOf(p.children);
  const align: string = p.align ?? 'center';
  const fallback: [number, number] = align === 'left' ? [0, 0.5] : align === 'right' ? [1, 0.5] : [0.5, 0.5];
  const families = (Array.isArray(p.fontFamily) ? p.fontFamily : p.fontFamily ? [p.fontFamily] : []) as string[];
  const style: CSSProperties = {
    whiteSpace: p.maxWidth ? 'pre-wrap' : 'pre',
    width: p.maxWidth ? p.maxWidth : 'max-content',
    fontFamily: [...families.map((f) => JSON.stringify(f)), "'Segoe UI'", 'system-ui', 'sans-serif'].join(', '),
    fontSize: p.fontSize ?? 64,
    fontWeight: p.fontWeight ?? 400,
    fontStyle: p.italic ? 'italic' : undefined,
    textAlign: align as CSSProperties['textAlign'],
    lineHeight: p.lineHeight ?? 1.2,
    letterSpacing: p.letterSpacing,
    color: '#ffffff',
  };
  const fill = p.fill as Paint | null | undefined;
  if (fill === null || fill === 'none') style.color = 'transparent';
  else if (typeof fill === 'string') style.color = fill;
  else if (fill && 'linear' in fill) {
    const l = fill.linear;
    const list = l.stops ? l.stops.map(([o, c]) => `${c} ${o * 100}%`) : (l.colors ?? []);
    style.backgroundImage = `linear-gradient(${l.angle ?? 180}deg, ${list.join(', ')})`;
    style.WebkitBackgroundClip = 'text';
    style.backgroundClip = 'text';
    style.color = 'transparent';
  } else if (fill && 'radial' in fill) {
    style.backgroundImage = `radial-gradient(${(fill.radial.colors ?? fill.radial.stops?.map((s) => s[1]) ?? []).join(', ')})`;
    style.WebkitBackgroundClip = 'text';
    style.backgroundClip = 'text';
    style.color = 'transparent';
  }
  if (typeof p.stroke === 'string' && p.stroke !== 'none') {
    style.WebkitTextStroke = `${p.strokeWidth ?? 1}px ${p.stroke}`;
    style.paintOrder = 'stroke fill';
  }

  // Per-glyph animation and typewriter reveals style every character on its own.
  let content: ReactNode = text;
  if (typeof p.glyph === 'function' || typeof p.reveal === 'number') {
    const chars = [...text];
    const count = chars.filter((c) => c !== '\n').length;
    let index = 0;
    let word = 0;
    let line = 0;
    let previousWasSpace = true;
    content = chars.map((char, key) => {
      if (char === '\n') {
        line++;
        previousWasSpace = true;
        return '\n';
      }
      const space = /\s/.test(char);
      if (!space && previousWasSpace && index > 0) word++;
      previousWasSpace = space;
      const g: GlyphStyle = (typeof p.glyph === 'function' && p.glyph({ index, count, word, line, char })) || {};
      let opacity = g.opacity ?? 1;
      if (typeof p.reveal === 'number') opacity *= Math.min(Math.max(p.reveal - index, 0), 1);
      index++;
      const transform = [
        g.x || g.y ? `translate(${g.x ?? 0}px, ${g.y ?? 0}px)` : '',
        g.rotation ? `rotate(${g.rotation}deg)` : '',
        g.scale !== undefined && g.scale !== 1 ? `scale(${g.scale})` : '',
      ].join(' ');
      return h(
        'span',
        {
          key,
          style: {
            display: 'inline-block',
            whiteSpace: 'pre',
            opacity,
            transform: transform.trim() || undefined,
            color: g.color,
            WebkitTextFillColor: g.color,
          },
        },
        char,
      );
    });
  }
  return anchored(p, fallback, style, content);
}

export function WebImage(p: Props): ReactElement | null {
  if (p.visible === false) return null;
  return anchored(
    p,
    [0.5, 0.5],
    {},
    h('img', {
      src: resolveAsset(p.src),
      style: {
        display: 'block',
        width: p.width,
        height: p.height,
        objectFit: p.fit ?? 'contain',
        borderRadius: p.radius,
      },
    }),
  );
}

/** A sound declared inside a browser-rendered component; the renderer collects it. */
export function WebSound(p: { src: string; time: number; volume: number; rate: number }): ReactElement {
  return h('dm-audio', {
    src: p.src,
    'data-time': p.time,
    'data-volume': p.volume,
    'data-rate': p.rate,
    style: { display: 'none' },
  });
}

/**
 * A video clip inside a browser-rendered component: a real `<video>` element moved to
 * the right position for every frame. The frame is held until the browser has decoded
 * the picture. Its soundtrack is reported to the renderer like any other sound.
 */
export function WebVideo(p: Props & { time: number; volume: number; rate: number }): ReactElement | null {
  const ref = useRef<HTMLVideoElement>(null);
  const { src, time } = p;
  useLayoutEffect(() => {
    const video = ref.current;
    if (!video) return;
    const handle = delayRender(`seeking ${src}`);
    let finished = false;
    const done = () => {
      if (finished) return;
      finished = true;
      video.removeEventListener('seeked', done);
      video.removeEventListener('loadeddata', seek);
      video.removeEventListener('error', failed);
      continueRender(handle);
    };
    const failed = () => {
      if (!finished) {
        finished = true;
        cancelRender(new Error(`<Video>: the browser cannot play ${src}`));
      }
    };
    function seek(): void {
      if (!video) return;
      if (Math.abs(video.currentTime - time) < 0.0005 && !video.seeking) return done();
      video.addEventListener('seeked', done);
      video.currentTime = time;
    }
    video.addEventListener('error', failed);
    if (video.readyState >= 2) seek();
    else video.addEventListener('loadeddata', seek);
    return done;
  }, [src, time]);
  if (p.visible === false) return null;
  return anchored(
    p,
    [0.5, 0.5],
    {},
    h('video', {
      ref,
      src: resolveAsset(src),
      muted: true,
      playsInline: true,
      preload: 'auto',
      style: {
        display: 'block',
        width: p.width,
        height: p.height,
        objectFit: p.fit ?? 'contain',
        borderRadius: p.radius,
      },
    }),
    p.volume > 0 ? h(WebSound, { src, time, volume: p.volume, rate: p.rate }) : null,
  );
}

/** `<Html>` inside a browser-rendered component is simply a box: we are already there. */
export function WebHtml(p: Props): ReactElement | null {
  if (p.visible === false) return null;
  const inner: CSSProperties = { width: p.width, height: p.height, overflow: 'hidden', borderRadius: p.radius };
  const css = p.css ? h('style', { dangerouslySetInnerHTML: { __html: p.css } }) : null;
  if (typeof p.url === 'string') {
    return anchored(p, [0.5, 0.5], inner, h('iframe', { src: resolveAsset(p.url), style: { border: 0, width: '100%', height: '100%' } }));
  }
  if (typeof p.html === 'string') {
    return anchored(p, [0.5, 0.5], inner, css, h('div', { style: { position: 'relative', width: '100%', height: '100%' }, dangerouslySetInnerHTML: { __html: p.html } }));
  }
  return anchored(p, [0.5, 0.5], inner, css, h('div', { style: { position: 'relative', width: '100%', height: '100%' } }, p.children));
}

/** Sounds declared in a rendered subtree, read back from the DOM. */
export function collectSounds(root: Element): { src: string; time: number; volume: number; playbackRate: number }[] {
  return Array.from(root.querySelectorAll('dm-audio')).map((el) => ({
    src: el.getAttribute('src') ?? '',
    time: Number(el.getAttribute('data-time')),
    volume: Number(el.getAttribute('data-volume')),
    playbackRate: Number(el.getAttribute('data-rate')),
  }));
}
