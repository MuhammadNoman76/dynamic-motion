/** A Google Fonts request recorded by `loadGoogleFont`. */
export interface GoogleFontRequest {
  family: string;
  weights: number[];
  italic: boolean;
}

interface Environment {
  /** Directory of the entry file. */
  root: string;
  /** Directory `staticFile()` resolves against. */
  publicDir: string;
  /** The page that hosts web components, once the worker has built it. */
  webPage?: string;
  /** Props given on the command line. */
  inputProps: Record<string, unknown>;
  fontFiles: string[];
  googleFonts: GoogleFontRequest[];
  /** Open `delayRender` handles: id to label. */
  pending: Map<number, string>;
  nextHandle: number;
  /** Wakes whoever waits for the handles. */
  onSettled: (() => void) | null;
  cancelled: Error | null;
}

const KEY = '__DMOTION_ENV__';

/** Per-process state shared by the worker and the SDK inside the project's bundle. */
export function env(): Environment {
  const g = globalThis as Record<string, unknown>;
  let e = g[KEY] as Environment | undefined;
  if (!e) {
    e = {
      root: '.',
      publicDir: './public',
      inputProps: {},
      fontFiles: [],
      googleFonts: [],
      pending: new Map(),
      nextHandle: 1,
      onSettled: null,
      cancelled: null,
    };
    g[KEY] = e;
  }
  return e;
}

/** True when the code runs inside the browser page of a web layer. */
export function inBrowser(): boolean {
  return typeof document !== 'undefined' && typeof window !== 'undefined';
}

/**
 * Turn a `src` into something the current environment can load. In the browser, paths
 * relative to the entry file and absolute paths become `file:` URLs.
 */
export function resolveAsset(src: string): string {
  if (!inBrowser() || /^(https?:|file:|data:|blob:)/i.test(src)) return src;
  const normalized = src.replace(/\\/g, '/');
  if (/^[A-Za-z]:\//.test(normalized)) return `file:///${encodeURI(normalized)}`;
  if (normalized.startsWith('/')) return `file://${encodeURI(normalized)}`;
  return `${env().root.replace(/\/+$/, '')}/${encodeURI(normalized)}`;
}

/** Resolves when every `delayRender` handle has been released. */
export function whenSettled(timeoutMs = 30_000): Promise<void> {
  const e = env();
  if (e.pending.size === 0) return Promise.resolve();
  return new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      const labels = [...e.pending.values()].join(', ');
      e.pending.clear();
      e.onSettled = null;
      reject(new Error(`delayRender was not continued within ${timeoutMs / 1000} s: ${labels}`));
    }, timeoutMs);
    e.onSettled = () => {
      clearTimeout(timer);
      e.onSettled = null;
      if (e.cancelled) {
        const error = e.cancelled;
        e.cancelled = null;
        reject(error);
      } else {
        resolve();
      }
    };
  });
}

/**
 * The path of a file in the project's `public/` folder, for use as `src`:
 * `<Image src={staticFile('logo.png')} />`.
 */
export function staticFile(name: string): string {
  const clean = name.replace(/^[/\\]+/, '');
  return `${env().publicDir.replace(/[/\\]+$/, '')}/${clean}`;
}

/** Props passed on the command line with `--props`. */
export function getInputProps<T = Record<string, unknown>>(): T {
  return env().inputProps as T;
}

/**
 * Make a font file (TTF/OTF, a path or URL) available to `<Text>`. Call it at module
 * level, then use the font's family name in `fontFamily`.
 */
export function loadFont(src: string): void {
  const e = env();
  if (!e.fontFiles.includes(src)) e.fontFiles.push(src);
}

/**
 * Use a Google Fonts family. It is downloaded once and cached, so later renders work
 * offline. Call it at module level:
 *
 * ```ts
 * loadGoogleFont('Inter', { weights: [400, 800] });
 * ```
 */
export function loadGoogleFont(
  family: string,
  options: { weights?: readonly number[]; italic?: boolean } = {},
): string {
  const e = env();
  const weights = [...(options.weights ?? [400])];
  const italic = options.italic ?? false;
  const existing = e.googleFonts.find((f) => f.family === family && f.italic === italic);
  if (existing) {
    for (const w of weights) if (!existing.weights.includes(w)) existing.weights.push(w);
  } else {
    e.googleFonts.push({ family, weights, italic });
  }
  if (inBrowser()) {
    // Inside a web layer the browser loads the font itself.
    const axis = italic
      ? `ital,wght@${[0, 1].flatMap((i) => weights.map((w) => `${i},${w}`)).join(';')}`
      : `wght@${weights.join(';')}`;
    const href = `https://fonts.googleapis.com/css2?family=${family.trim().replace(/ /g, '+')}:${axis}&display=swap`;
    if (!document.querySelector(`link[href="${href}"]`)) {
      const link = document.createElement('link');
      link.rel = 'stylesheet';
      link.href = href;
      document.head.appendChild(link);
    }
  }
  return family;
}

/**
 * Tell the renderer to wait before capturing the frame, for example while data loads.
 * Returns a handle for `continueRender`.
 *
 * ```tsx
 * const [handle] = useState(() => delayRender('loading chart data'));
 * useEffect(() => {
 *   fetch(url).then((r) => r.json()).then((d) => { setData(d); continueRender(handle); });
 * }, []);
 * ```
 */
export function delayRender(label = 'delayRender'): number {
  const e = env();
  const handle = e.nextHandle++;
  e.pending.set(handle, label);
  return handle;
}

/** Release a handle from `delayRender`. */
export function continueRender(handle: number): void {
  const e = env();
  e.pending.delete(handle);
  if (e.pending.size === 0) e.onSettled?.();
}

/** Abort the render with an error, for example when loading data failed. */
export function cancelRender(error: unknown): never {
  const e = env();
  const err = error instanceof Error ? error : new Error(String(error));
  e.cancelled = err;
  e.pending.clear();
  e.onSettled?.();
  throw err;
}
