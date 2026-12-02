import type { ReactNode } from 'react';

/** A color (`'#6366f1'`, `'rgb(99 102 241)'`, `'white'`) or a gradient. */
export type Paint = string | Gradient;

export type GradientStops = readonly string[] | readonly (readonly [number, string])[];

export type Gradient =
  | { linear: { angle?: number; from?: [number, number]; to?: [number, number]; colors?: string[]; stops?: [number, string][] } }
  | { radial: { center?: [number, number]; radius?: number; colors?: string[]; stops?: [number, string][] } }
  | { sweep: { center?: [number, number]; angle?: number; colors?: string[]; stops?: [number, string][] } };

export type BlendMode =
  | 'normal' | 'multiply' | 'screen' | 'overlay' | 'darken' | 'lighten' | 'colorDodge'
  | 'colorBurn' | 'hardLight' | 'softLight' | 'difference' | 'exclusion' | 'hue'
  | 'saturation' | 'color' | 'luminosity' | 'add';

export type AnchorName =
  | 'center' | 'top' | 'bottom' | 'left' | 'right'
  | 'top-left' | 'top-right' | 'bottom-left' | 'bottom-right';

export interface Shadow {
  color?: string;
  x?: number;
  y?: number;
  blur?: number;
}

export interface Glow {
  color: string;
  radius: number;
  /** `1` = normal, higher is more intense. */
  strength?: number;
}

/** Props shared by every visual node. */
export interface NodeProps {
  /** Position of the node's anchor in its parent, in pixels. */
  x?: number;
  y?: number;
  /** Uniform scale, or `[x, y]`. */
  scale?: number | readonly [number, number];
  scaleX?: number;
  scaleY?: number;
  /** Degrees, clockwise. */
  rotation?: number;
  skewX?: number;
  skewY?: number;
  /**
   * The point of the node that sits at `x, y` and that it scales and rotates around,
   * relative to its box: `[0.5, 0.5]` or `'center'`, `[0, 0]` or `'top-left'`, ...
   */
  anchor?: readonly [number, number] | AnchorName;
  /** Like `anchor`, but an absolute point in the node's own coordinates. */
  pivot?: readonly [number, number];
  opacity?: number;
  blend?: BlendMode;
  /** `false` removes the node (and its sound). */
  visible?: boolean;
  /** Gaussian blur radius in pixels. */
  blur?: number;
  shadow?: Shadow | readonly Shadow[];
  glow?: Glow;
  /** Color adjustments; `1` leaves the picture unchanged. */
  brightness?: number;
  contrast?: number;
  saturate?: number;
  /** Degrees. */
  hueRotate?: number;
  /** `0..1`. */
  grayscale?: number;
  /** `0..1`. */
  invert?: number;
}

export interface PaintProps {
  /** Fill color or gradient; `null` or `'none'` for no fill. */
  fill?: Paint | null;
  /** Outline color or gradient. */
  stroke?: Paint | null;
  strokeWidth?: number;
  lineCap?: 'butt' | 'round' | 'square';
  lineJoin?: 'miter' | 'round' | 'bevel';
  miterLimit?: number;
  /** Dash pattern: alternating on/off lengths. */
  dash?: readonly number[];
  dashOffset?: number;
}

export interface TrimProps {
  /** Draw only part of the outline: where it starts, `0..1` of its length. */
  trimStart?: number;
  /** Where the visible part ends. Animate from 0 to 1 for a "draw on" effect. */
  trimEnd?: number;
  /** Shift the visible window along the outline. */
  trimOffset?: number;
}

export interface ShapeProps extends NodeProps, PaintProps, TrimProps {}

export interface GroupProps extends NodeProps {
  children?: ReactNode;
}

export interface RectProps extends ShapeProps {
  width: number;
  height: number;
  /** Corner radius. */
  radius?: number;
}

export interface CircleProps extends ShapeProps {
  radius: number;
}

export interface EllipseProps extends ShapeProps {
  width: number;
  height: number;
}

export interface LineProps extends ShapeProps {
  x1?: number;
  y1?: number;
  x2: number;
  y2: number;
}

export interface PolygonProps extends ShapeProps {
  points: readonly (readonly [number, number])[];
}

export interface RegularPolygonProps extends ShapeProps {
  sides: number;
  radius: number;
}

export interface StarProps extends ShapeProps {
  /** Number of tips. Default 5. */
  points?: number;
  outerRadius: number;
  /** Default: half the outer radius. */
  innerRadius?: number;
}

export interface ArcProps extends ShapeProps {
  radius: number;
  /** Degrees; `0` is 12 o'clock, clockwise. */
  startAngle?: number;
  /** Degrees of arc to draw. */
  sweep?: number;
}

export interface PathProps extends ShapeProps {
  /** SVG path data. */
  d: string;
}

/** What a per-glyph animation function knows about a glyph. */
export interface GlyphInfo {
  /** Index of the glyph in reading order. */
  index: number;
  /** Total number of glyphs. */
  count: number;
  /** Index of the word the glyph belongs to. */
  word: number;
  /** Index of the line (explicit line breaks only). */
  line: number;
  char: string;
}

export interface GlyphStyle {
  /** Offset in pixels. */
  x?: number;
  y?: number;
  scale?: number;
  /** Degrees. */
  rotation?: number;
  opacity?: number;
  color?: string;
}

export interface TextProps extends NodeProps, PaintProps {
  /** The text; alternatively pass it as children. */
  text?: string;
  /** Family name or a fallback list. */
  fontFamily?: string | readonly string[];
  fontSize?: number;
  fontWeight?: number | 'normal' | 'bold';
  italic?: boolean;
  /** Also anchors the block on the matching edge unless `anchor` is given. */
  align?: 'left' | 'center' | 'right';
  /** Multiple of the font size. */
  lineHeight?: number;
  /** Extra pixels between letters. */
  letterSpacing?: number;
  /** Wrap lines longer than this many pixels. */
  maxWidth?: number;
  /** Typewriter: show only the first N glyphs (fractions fade the next one in). */
  reveal?: number;
  /**
   * Animate every glyph on its own: return an offset, scale, rotation, opacity or color
   * per glyph. Real text shaping still applies, so kerning stays intact.
   */
  glyph?: (info: GlyphInfo) => GlyphStyle | undefined;
  children?: ReactNode;
}

export interface MediaBoxProps extends NodeProps {
  /** Box width; with only one of width/height the aspect ratio is kept. */
  width?: number;
  height?: number;
  fit?: 'contain' | 'cover' | 'fill';
  /** Corner radius. */
  radius?: number;
}

export interface ImageProps extends MediaBoxProps {
  /** A path (relative to the entry file), an imported asset or a URL. */
  src: string;
}

export interface MediaTimingProps {
  /** A path (relative to the entry file), an imported asset or a URL. */
  src: string;
  /** Frames of the source to skip at the beginning. */
  startFrom?: number;
  /** Frame of the source at which playback stops. */
  endAt?: number;
  /** Alias of `startFrom`. */
  trimBefore?: number;
  /** Alias of `endAt`. */
  trimAfter?: number;
  playbackRate?: number;
  /**
   * Linear gain, or a function of the frame (counted from when the media started):
   * `volume={(f) => interpolate(f, [0, 30], [0, 1], { extrapolateRight: 'clamp' })}`.
   */
  volume?: number | ((frame: number) => number);
  muted?: boolean;
}

export interface VideoProps extends MediaBoxProps, MediaTimingProps {}

export type AudioProps = MediaTimingProps;

export interface MaskProps {
  /** How the mask's pixels are read. Default `alpha`. */
  mode?: 'alpha' | 'invertedAlpha' | 'luminance' | 'invertedLuminance';
  children?: ReactNode;
}

export interface HtmlProps extends NodeProps {
  /** Viewport width in CSS pixels. Default: the composition width. */
  width?: number;
  /** Viewport height in CSS pixels. Default: the composition height. */
  height?: number;
  /** CSS for the layer. */
  css?: string;
  /** Extra markup for `<head>`: web fonts, stylesheets, scripts. */
  head?: string;
  /** Stylesheet URLs to link. */
  stylesheets?: readonly string[];
  /** Load Tailwind's browser build so utility classes just work. */
  tailwind?: boolean;
  /** Raw markup instead of children. */
  html?: string;
  /** A page to load instead of children: a URL or a local `.html` file. */
  src?: string;
  /**
   * `false`: the layer looks the same on every frame, capture it once (fast).
   * `true`: capture every frame. Default: detected from running animations and scripts.
   */
  animated?: boolean;
  /** Data for the page's own scripts, available as `window.dmotion.props`. */
  pageProps?: unknown;
  /** Corner radius. */
  radius?: number;
  /** Ordinary HTML/SVG elements. They are laid out by a real browser engine. */
  children?: ReactNode;
}
