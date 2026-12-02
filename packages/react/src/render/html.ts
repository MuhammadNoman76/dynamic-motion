import type { Child, Instance } from './tree.js';

const VOID = new Set([
  'area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr',
]);

/** Elements whose text content is not HTML-escaped. */
const RAW_TEXT = new Set(['script', 'style']);

/** CSS properties that take plain numbers; everything else gets `px`. */
const UNITLESS = new Set([
  'animationIterationCount', 'aspectRatio', 'borderImageOutset', 'borderImageSlice',
  'borderImageWidth', 'boxFlex', 'boxFlexGroup', 'boxOrdinalGroup', 'columnCount', 'columns',
  'flex', 'flexGrow', 'flexPositive', 'flexShrink', 'flexNegative', 'flexOrder', 'gridArea',
  'gridRow', 'gridRowEnd', 'gridRowSpan', 'gridRowStart', 'gridColumn', 'gridColumnEnd',
  'gridColumnSpan', 'gridColumnStart', 'fontWeight', 'lineClamp', 'lineHeight', 'opacity',
  'order', 'orphans', 'scale', 'tabSize', 'widows', 'zIndex', 'zoom', 'fillOpacity',
  'floodOpacity', 'stopOpacity', 'strokeDasharray', 'strokeDashoffset', 'strokeMiterlimit',
  'strokeOpacity', 'strokeWidth',
]);

/** React prop names whose HTML attribute is spelled differently. */
const RENAMED: Record<string, string> = {
  className: 'class', htmlFor: 'for', tabIndex: 'tabindex', crossOrigin: 'crossorigin',
  srcSet: 'srcset', autoPlay: 'autoplay', playsInline: 'playsinline', colSpan: 'colspan',
  rowSpan: 'rowspan', contentEditable: 'contenteditable', spellCheck: 'spellcheck',
  xlinkHref: 'xlink:href', xmlnsXlink: 'xmlns:xlink', xmlSpace: 'xml:space', xmlLang: 'xml:lang',
};

/** SVG presentation attributes React spells in camelCase and SVG spells with hyphens. */
const HYPHENATED = new Set([
  'strokeWidth', 'strokeLinecap', 'strokeLinejoin', 'strokeDasharray', 'strokeDashoffset',
  'strokeOpacity', 'strokeMiterlimit', 'fillOpacity', 'fillRule', 'clipPath', 'clipRule',
  'fontFamily', 'fontSize', 'fontWeight', 'fontStyle', 'fontVariant', 'textAnchor',
  'textDecoration', 'textRendering', 'dominantBaseline', 'alignmentBaseline', 'baselineShift',
  'stopColor', 'stopOpacity', 'floodColor', 'floodOpacity', 'lightingColor',
  'colorInterpolation', 'colorInterpolationFilters', 'letterSpacing', 'wordSpacing',
  'markerStart', 'markerMid', 'markerEnd', 'shapeRendering', 'vectorEffect', 'pointerEvents',
  'imageRendering', 'paintOrder', 'transformOrigin', 'writingMode', 'unicodeBidi',
]);

const kebab = (name: string) => name.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);

const escapeText = (s: string) =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

const escapeAttr = (s: string) =>
  s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');

/** A React style object as CSS text. */
export function styleToCss(style: Record<string, unknown>): string {
  let css = '';
  for (const [key, value] of Object.entries(style)) {
    if (value === null || value === undefined || typeof value === 'boolean' || value === '') continue;
    const name = key.startsWith('--') ? key : kebab(key).replace(/^(webkit|moz|ms|o)-/, '-$1-');
    // Vendor-prefixed properties follow the rules of the property they prefix.
    const plain = key.replace(/^(Webkit|Moz|ms|O)(?=[A-Z])/, '');
    const unitless = UNITLESS.has(key) || UNITLESS.has(plain.charAt(0).toLowerCase() + plain.slice(1));
    const text =
      typeof value === 'number' && value !== 0 && !unitless && !key.startsWith('--')
        ? `${value}px`
        : String(value);
    css += `${name}:${text};`;
  }
  return css;
}

function attributes(props: Record<string, unknown>): string {
  let out = '';
  for (const [key, value] of Object.entries(props)) {
    if (
      key === 'children' || key === 'key' || key === 'ref' || key === 'dangerouslySetInnerHTML' ||
      key === 'suppressHydrationWarning' || value === null || value === undefined ||
      typeof value === 'function' || typeof value === 'symbol'
    ) {
      continue;
    }
    if (key === 'style') {
      if (typeof value === 'object') {
        const css = styleToCss(value as Record<string, unknown>);
        if (css) out += ` style="${escapeAttr(css)}"`;
      }
      continue;
    }
    const name = RENAMED[key] ?? (HYPHENATED.has(key) ? kebab(key) : key);
    if (!/^[A-Za-z_:][\w:.-]*$/.test(name)) continue;
    if (value === true) out += ` ${name}`;
    else if (value === false) {
      // `aria-*` and `data-*` keep an explicit "false"; plain boolean attributes vanish.
      if (name.startsWith('aria-') || name.startsWith('data-')) out += ` ${name}="false"`;
    } else out += ` ${name}="${escapeAttr(String(value))}"`;
  }
  return out;
}

function element(inst: Instance): string {
  if (inst.hidden) return '';
  const tag = inst.type;
  if (tag.startsWith('dm-')) {
    throw new Error(
      `<${componentName(tag)}> cannot be used inside <Html>. Inside <Html> only HTML and ` +
        `SVG elements work; put native nodes next to the <Html> layer instead.`,
    );
  }
  if (!/^[A-Za-z][\w:.-]*$/.test(tag)) throw new Error(`Invalid HTML tag name ${JSON.stringify(tag)}`);
  const open = `<${tag}${attributes(inst.props)}>`;
  if (VOID.has(tag)) return open;
  const raw = inst.props.dangerouslySetInnerHTML as { __html?: unknown } | undefined;
  const inner =
    raw && raw.__html !== undefined && raw.__html !== null
      ? String(raw.__html)
      : childrenToHtml(inst.children, RAW_TEXT.has(tag));
  return `${open}${inner}</${tag}>`;
}

/** Serialize host instances (the children of an `<Html>` layer) to markup. */
export function childrenToHtml(children: readonly Child[], rawText = false): string {
  let out = '';
  for (const child of children) {
    if (child.hidden) continue;
    if ('text' in child) out += rawText ? child.text : escapeText(child.text);
    else out += element(child);
  }
  return out;
}

export function componentName(type: string): string {
  return type
    .replace(/^dm-/, '')
    .split('-')
    .map((p) => p.charAt(0).toUpperCase() + p.slice(1))
    .join('');
}
