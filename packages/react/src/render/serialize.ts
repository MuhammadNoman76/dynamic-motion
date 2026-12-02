import type { GlyphInfo, GlyphStyle, Shadow } from '../nodes/types.js';
import { childrenToHtml, componentName } from './html.js';
import type { Child, Instance, WireNode } from './tree.js';

const TYPES: Record<string, string> = {
  'dm-group': 'group',
  'dm-rect': 'rect',
  'dm-circle': 'circle',
  'dm-ellipse': 'ellipse',
  'dm-line': 'line',
  'dm-polygon': 'polygon',
  'dm-polyline': 'polyline',
  'dm-regular-polygon': 'regularPolygon',
  'dm-star': 'star',
  'dm-arc': 'arc',
  'dm-path': 'path',
  'dm-text': 'text',
  'dm-image': 'image',
  'dm-video': 'video',
  'dm-audio': 'audio',
  'dm-html': 'html',
};

const ANCHORS: Record<string, [number, number]> = {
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

/** Keys copied to the wire unchanged when they hold a number. */
const NUMBERS = [
  'x', 'y', 'scaleX', 'scaleY', 'rotation', 'skewX', 'skewY', 'opacity',
  'width', 'height', 'radius', 'sides', 'innerRadius', 'outerRadius', 'startAngle', 'sweep',
  'x1', 'y1', 'x2', 'y2', 'trimStart', 'trimEnd', 'trimOffset',
  'fontSize', 'lineHeight', 'letterSpacing', 'maxWidth', 'reveal',
  'time', 'volume', 'playbackRate', 'frame', 'fps', 'duration',
] as const;

function fail(inst: Instance, message: string): never {
  throw new Error(`<${componentName(inst.type)}>: ${message}`);
}

function number(inst: Instance, key: string, value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    fail(inst, `${key} must be a finite number, got ${String(value)}`);
  }
  return value;
}

/** Transform, compositing, paint and other props shared by all node types. */
function common(inst: Instance, out: WireNode): void {
  const p = inst.props;
  for (const key of NUMBERS) {
    const v = p[key];
    if (v !== undefined && v !== null) out[key] = number(inst, key, v);
  }
  if (p.scale !== undefined && p.scale !== null) {
    out.scale = Array.isArray(p.scale)
      ? [number(inst, 'scale', p.scale[0]), number(inst, 'scale', p.scale[1])]
      : number(inst, 'scale', p.scale);
  }
  if (p.anchor !== undefined && p.anchor !== null) {
    const a = typeof p.anchor === 'string' ? ANCHORS[p.anchor] : p.anchor;
    if (!Array.isArray(a) || a.length !== 2) fail(inst, `unknown anchor ${JSON.stringify(p.anchor)}`);
    out.anchor = [number(inst, 'anchor', a[0]), number(inst, 'anchor', a[1])];
  }
  if (p.pivot) out.pivot = [number(inst, 'pivot', p.pivot[0]), number(inst, 'pivot', p.pivot[1])];
  if (p.blend && p.blend !== 'normal') out.blend = p.blend;

  const effects: Record<string, unknown>[] = [];
  const adjust: Record<string, number> = {};
  if (typeof p.brightness === 'number') adjust.brightness = p.brightness;
  if (typeof p.contrast === 'number') adjust.contrast = p.contrast;
  if (typeof p.saturate === 'number') adjust.saturation = p.saturate;
  if (typeof p.grayscale === 'number') {
    adjust.saturation = (adjust.saturation ?? 1) * (1 - Math.min(Math.max(p.grayscale, 0), 1));
  }
  if (typeof p.hueRotate === 'number') adjust.hue = p.hueRotate;
  if (typeof p.invert === 'number') adjust.invert = p.invert;
  if (Object.keys(adjust).length > 0) effects.push({ type: 'adjust', ...adjust });
  if (typeof p.blur === 'number' && p.blur > 0) effects.push({ type: 'blur', radius: p.blur });
  if (p.shadow) {
    for (const s of (Array.isArray(p.shadow) ? p.shadow : [p.shadow]) as Shadow[]) {
      effects.push({ type: 'shadow', color: s.color ?? '#00000080', x: s.x ?? 0, y: s.y ?? 0, blur: s.blur ?? 0 });
    }
  }
  if (p.glow) {
    effects.push({ type: 'glow', color: p.glow.color, radius: p.glow.radius, strength: p.glow.strength ?? 1 });
  }
  if (effects.length > 0) out.effects = effects;

  if ('fill' in p && p.fill !== undefined) out.fill = p.fill === 'none' ? null : p.fill;
  if ('stroke' in p && p.stroke !== undefined) {
    if (p.stroke === null || p.stroke === 'none') out.stroke = null;
    else {
      const stroke: Record<string, unknown> = { paint: p.stroke, width: p.strokeWidth ?? 1 };
      if (p.lineCap) stroke.cap = p.lineCap;
      if (p.lineJoin) stroke.join = p.lineJoin;
      if (typeof p.miterLimit === 'number') stroke.miterLimit = p.miterLimit;
      if (p.dash) stroke.dash = p.dash;
      if (typeof p.dashOffset === 'number') stroke.dashOffset = p.dashOffset;
      out.stroke = stroke;
    }
  }
}

function textContent(inst: Instance): string {
  if (typeof inst.props.text === 'string') return inst.props.text;
  let s = '';
  for (const c of inst.children) {
    if (c.hidden) continue;
    if ('text' in c) s += c.text;
    else fail(inst, `only text is allowed inside <Text>, found <${componentName(c.type)}>`);
  }
  return s;
}

function glyphs(text: string, fn: (info: GlyphInfo) => GlyphStyle | undefined): GlyphStyle[] {
  // One glyph per character; line breaks are not glyphs. Matches the renderer for
  // scripts without ligatures or reordering.
  const chars = [...text].filter((c) => c !== '\n' && c !== '\r');
  const count = chars.length;
  const out: GlyphStyle[] = [];
  let word = 0;
  let line = 0;
  let previousWasSpace = true;
  let i = 0;
  for (const c of [...text]) {
    if (c === '\r') continue;
    if (c === '\n') {
      line++;
      previousWasSpace = true;
      continue;
    }
    const space = /\s/.test(c);
    if (!space && previousWasSpace && i > 0) word++;
    previousWasSpace = space;
    out.push(fn({ index: i, count, word, line, char: c }) ?? {});
    i++;
  }
  return out;
}

function node(inst: Instance): WireNode | null {
  if (inst.hidden || inst.props.visible === false) return null;
  const type = TYPES[inst.type];
  if (!type) {
    if (inst.type === 'dm-mask') {
      throw new Error('<Mask> must be a direct child of <Group>');
    }
    throw new Error(
      `<${inst.type}> is an HTML element and can only be used inside <Html>. ` +
        `Use <Group>, <Rect>, <Text> and friends for native layers.`,
    );
  }
  const p = inst.props;
  const out: WireNode = { type };
  common(inst, out);

  switch (type) {
    case 'group': {
      const [children, mask] = childNodes(inst);
      if (mask) {
        // The mask is expressed in the group's own coordinates, so it moves with it.
        out.children = [{ type: 'group', mask, children }];
      } else {
        out.children = children;
      }
      break;
    }
    case 'polygon':
    case 'polyline':
      if (!Array.isArray(p.points)) fail(inst, 'points must be an array of [x, y] pairs');
      out.points = p.points;
      break;
    case 'star':
      if (p.points !== undefined) out.points = number(inst, 'points', p.points);
      break;
    case 'path':
      if (typeof p.d !== 'string') fail(inst, 'd must be SVG path data');
      out.d = p.d;
      break;
    case 'text': {
      const text = textContent(inst);
      out.text = text;
      if (p.fontFamily) out.fontFamily = p.fontFamily;
      if (p.fontWeight !== undefined) {
        out.fontWeight = p.fontWeight === 'bold' ? 700 : p.fontWeight === 'normal' ? 400 : p.fontWeight;
      }
      if (p.italic) out.italic = true;
      if (p.align) out.align = p.align;
      if (typeof p.glyph === 'function') out.glyphs = glyphs(text, p.glyph);
      break;
    }
    case 'image':
    case 'video':
    case 'audio':
      if (typeof p.src !== 'string' || p.src === '') fail(inst, 'src must be a path or URL');
      out.src = p.src;
      if (p.fit) out.fit = p.fit;
      break;
    case 'html':
      if (typeof p.url === 'string') out.url = p.url;
      else out.html = typeof p.html === 'string' ? p.html : childrenToHtml(inst.children);
      if (p.css) out.css = p.css;
      if (p.head) out.head = p.head;
      if (typeof p.animated === 'boolean') out.animated = p.animated;
      if (p.sound === true) out.sound = true;
      if (p.pageProps !== undefined) out.props = p.pageProps;
      break;
    default:
      break;
  }
  if (type !== 'group' && type !== 'text' && type !== 'html') {
    for (const c of inst.children) {
      if (!c.hidden && !('text' in c && c.text.trim() === '')) {
        fail(inst, 'does not take children');
      }
    }
  }
  return out;
}

/** Children of a group as wire nodes, with a `<Mask>` child split off. */
function childNodes(inst: Instance): [WireNode[], { node: WireNode; mode?: string } | null] {
  const children: WireNode[] = [];
  let mask: { node: WireNode; mode?: string } | null = null;
  for (const c of inst.children) {
    if (c.hidden) continue;
    if ('text' in c) {
      if (c.text.trim() === '') continue;
      throw new Error(
        `Text ${JSON.stringify(c.text.slice(0, 40))} must be wrapped in <Text>.`,
      );
    }
    if (c.type === 'dm-mask') {
      if (mask) throw new Error('<Group> can only have one <Mask>');
      const [shapes] = childNodes(c);
      mask = {
        node: shapes.length === 1 ? shapes[0]! : { type: 'group', children: shapes },
        ...(c.props.mode ? { mode: c.props.mode } : {}),
      };
      continue;
    }
    const n = node(c);
    if (n) children.push(n);
  }
  return [children, mask];
}

/** Turn the rendered tree of a frame into the scene the native renderer draws. */
export function serialize(children: readonly Child[]): WireNode {
  const [nodes, mask] = childNodes({ type: 'dm-group', props: {}, children: children as Child[] });
  if (mask) throw new Error('<Mask> must be a direct child of <Group>');
  return { type: 'group', children: nodes };
}
