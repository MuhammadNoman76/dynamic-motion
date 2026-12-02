/**
 * The worker the `dmotion` binary starts for React/TypeScript projects.
 *
 * It bundles the entry file with esbuild, loads the bundle and then answers requests
 * (newline-delimited JSON on stdin/stdout): list the compositions, resolve metadata,
 * evaluate a frame into a scene description. Pixels are never produced here.
 *
 * Projects that use web components get a second bundle, for the browser, plus the page
 * that hosts it. The renderer loads that page for the layers that need it.
 */
import { builtinModules, createRequire } from 'node:module';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { fileURLToPath, pathToFileURL } from 'node:url';
import * as esbuild from 'esbuild';
import type { Runtime } from './runtime.js';

const ASSETS =
  /\.(png|jpe?g|webp|gif|avif|bmp|svg|mp4|mov|webm|mkv|m4v|mp3|wav|aac|m4a|ogg|flac|opus|ttf|otf|ttc|woff2?|riv|wasm)$/i;

/** Packages the SDK's ready-made components load on demand; projects install what they use. */
const OPTIONAL = /^(lottie-web|three|@rive-app\/canvas)(\/.*)?$/;

// stdout is the protocol channel: send everything the project prints to stderr instead.
const protocolWrite = process.stdout.write.bind(process.stdout);
process.stdout.write = ((chunk: any, ...rest: any[]) =>
  (process.stderr.write as any)(chunk, ...rest)) as typeof process.stdout.write;
for (const method of ['log', 'info', 'debug'] as const) {
  console[method] = (...args: unknown[]) => console.error(...args);
}

function send(message: Record<string, unknown>): void {
  protocolWrite(`${JSON.stringify(message)}\n`);
}

function formatBuildErrors(errors: esbuild.Message[]): string {
  return errors
    .slice(0, 5)
    .map((e) => {
      const at = e.location ? `${e.location.file}:${e.location.line}:${e.location.column}: ` : '';
      const line = e.location?.lineText ? `\n    ${e.location.lineText.trim()}` : '';
      return `${at}${e.text}${line}`;
    })
    .join('\n');
}

function describe(error: unknown): string {
  const failure = error as Partial<esbuild.BuildFailure>;
  if (Array.isArray(failure?.errors) && failure.errors.length > 0) {
    return formatBuildErrors(failure.errors);
  }
  if (error instanceof Error) {
    const stack = (error.stack ?? '')
      .split('\n')
      .slice(1)
      .filter((l) => !l.includes('node_modules') && !l.includes('node:internal'))
      .slice(0, 4)
      .join('\n');
    return stack ? `${error.message}\n${stack}` : error.message;
  }
  return String(error);
}

function parseArgs(): { entry: string; watch: boolean } {
  const args = process.argv.slice(2);
  const i = args.indexOf('--entry');
  const entry = i >= 0 ? args[i + 1] : undefined;
  if (!entry) {
    console.error('usage: server.js --entry <file> [--watch]');
    process.exit(2);
  }
  return { entry: path.resolve(entry), watch: args.includes('--watch') };
}

/** The nearest directory with a package.json, or the entry's own directory. */
function projectRoot(entry: string): string {
  let dir = path.dirname(entry);
  for (;;) {
    if (fs.existsSync(path.join(dir, 'package.json'))) return dir;
    const parent = path.dirname(dir);
    if (parent === dir) return path.dirname(entry);
    dir = parent;
  }
}

const { entry, watch } = parseArgs();
const root = projectRoot(entry);
const sdkDir = path.dirname(fileURLToPath(import.meta.url));
const outDir = fs.existsSync(path.join(root, 'node_modules'))
  ? path.join(root, 'node_modules', '.cache', 'dynamic-motion')
  : path.join(os.tmpdir(), 'dynamic-motion', Buffer.from(root).toString('hex').slice(-24));
const outfile = path.join(outDir, `bundle-${process.pid}.cjs`);
const requireBundle = createRequire(outfile);
const mode = watch ? '"development"' : '"production"';
const loaders: Record<string, esbuild.Loader> = {
  '.css': 'text',
  '.html': 'text',
  '.txt': 'text',
  '.srt': 'text',
  '.vtt': 'text',
  '.glsl': 'text',
};

const globals = globalThis as Record<string, any>;

/** The bundle that is currently loaded, to tell real changes from no-op rebuilds. */
let loadedBundle = '';

/** Evaluate the freshly built bundle and return the runtime it registered. */
function load(): Runtime {
  loadedBundle = fs.readFileSync(outfile, 'utf8');
  globals.__DMOTION_RUNTIME__?.reset?.();
  globals.__DMOTION_RUNTIME__ = undefined;
  globals.__DMOTION_ENV__ = {
    root: path.dirname(entry),
    publicDir: path.join(root, 'public'),
    inputProps: {},
    fontFiles: [],
    googleFonts: [],
    pending: new Map(),
    nextHandle: 1,
    onSettled: null,
    cancelled: null,
  };
  delete requireBundle.cache[outfile];
  requireBundle(outfile);
  const loaded = globals.__DMOTION_RUNTIME__ as Runtime | undefined;
  if (!loaded) {
    throw new Error(
      `${path.relative(process.cwd(), entry) || entry} did not call registerRoot(). ` +
        `Import it from 'dynamic-motion' and pass the component that renders your <Composition>s.`,
    );
  }
  return loaded;
}

/** `import logo from './logo.png'` gives something usable as `src` where the code runs. */
function assetsPlugin(forBrowser: boolean): esbuild.Plugin {
  return {
    name: 'dmotion-assets',
    setup(build) {
      build.onLoad({ filter: ASSETS }, (args) => ({
        contents: `module.exports = ${JSON.stringify(forBrowser ? pathToFileURL(args.path).href : args.path)};`,
        loader: 'js',
      }));
    },
  };
}

const resolvePlugin: esbuild.Plugin = {
  name: 'dmotion-resolve',
  setup(build) {
    // One copy of React, the project's, no matter where the SDK itself is installed.
    build.onResolve(
      { filter: /^(react|react\/.*|react-dom|react-dom\/.*|dynamic-motion)$/ },
      async (args) => {
        if (args.pluginData?.dmotion) return undefined;
        const options = { kind: args.kind, pluginData: { dmotion: true } };
        const fromProject = await build.resolve(args.path, { ...options, resolveDir: root });
        if (fromProject.errors.length === 0) return fromProject;
        // Projects without their own node_modules use the SDK's copies.
        if (args.path === 'dynamic-motion') return { path: path.join(sdkDir, 'index.js') };
        const fromSdk = await build.resolve(args.path, { ...options, resolveDir: sdkDir });
        return fromSdk.errors.length === 0 ? fromSdk : undefined;
      },
    );
    // Optional packages: bundle them when installed, otherwise explain what to install
    // at the moment a component actually needs one.
    build.onResolve({ filter: OPTIONAL }, async (args) => {
      if (args.pluginData?.dmotion) return undefined;
      const options = { kind: args.kind, pluginData: { dmotion: true } };
      for (const resolveDir of [root, sdkDir]) {
        const found = await build.resolve(args.path, { ...options, resolveDir });
        if (found.errors.length === 0) return found;
      }
      return { path: args.path, namespace: 'dmotion-missing' };
    });
    build.onLoad({ filter: /.*/, namespace: 'dmotion-missing' }, (args) => ({
      contents: `throw new Error(${JSON.stringify(
        `This component needs the "${args.path}" package. Install it with: npm install ${args.path}`,
      )});`,
      loader: 'js',
    }));
  },
};

/** Code shared with native compositions may import Node modules; the browser gets stubs. */
const nodeStubsPlugin: esbuild.Plugin = {
  name: 'dmotion-node-stubs',
  setup(build) {
    const names = builtinModules
      .filter((m) => !m.startsWith('_'))
      .map((m) => m.replace(/[/\\^$*+?.()|[\]{}]/g, '\\$&'));
    const filter = new RegExp(`^(node:.+|${names.join('|')})$`);
    build.onResolve({ filter }, (args) => ({ path: args.path, namespace: 'dmotion-node-stub' }));
    build.onLoad({ filter: /.*/, namespace: 'dmotion-node-stub' }, () => ({
      contents: 'module.exports = {};',
      loader: 'js',
    }));
  },
};

let runtime: Runtime | null = null;
let firstBuild = true;
let webVersion = 0;
const webFiles: string[] = [];

function remove(file: string): void {
  try {
    fs.unlinkSync(file);
  } catch {
    // Already gone.
  }
}

function cleanup(): void {
  for (const file of [outfile, `${outfile}.map`, ...webFiles]) remove(file);
}

/** True if a scene contains a layer that the browser page still has to be built for. */
function needsWebPage(node: any): boolean {
  if (!node || typeof node !== 'object') return false;
  if (node.type === 'html' && typeof node.url === 'string' && node.url.startsWith('web:')) return true;
  if (node.mask && needsWebPage(node.mask.node)) return true;
  return Array.isArray(node.children) && node.children.some(needsWebPage);
}

function bundleWeb(base: string): Promise<unknown> {
  return esbuild.build({
    stdin: {
      contents: [
        `import ${JSON.stringify(entry)};`,
        `import { startWebRuntime } from 'dynamic-motion';`,
        `import { createRoot } from 'react-dom/client';`,
        `import { flushSync } from 'react-dom';`,
        // Compositions rendered by the browser register themselves when the root runs.
        `try { globalThis.__DMOTION_RUNTIME__ && globalThis.__DMOTION_RUNTIME__.compositions(); } catch (e) { console.warn(e); }`,
        `startWebRuntime({ createRoot, flushSync });`,
      ].join('\n'),
      resolveDir: root,
      sourcefile: 'dmotion-web-entry.js',
      loader: 'js',
    },
    outfile: `${base}.js`,
    bundle: true,
    platform: 'browser',
    format: 'iife',
    target: 'chrome100',
    jsx: 'automatic',
    logLevel: 'silent',
    absWorkingDir: root,
    define: { 'process.env.NODE_ENV': mode, global: 'globalThis' },
    loader: loaders,
    plugins: [assetsPlugin(true), resolvePlugin, nodeStubsPlugin],
  });
}

/**
 * Build the browser bundle and its page, and tell the runtime where the page is. This
 * happens the first time a frame contains a web component, so projects that never use
 * one need neither the extra build nor `react-dom`.
 */
async function buildWeb(): Promise<void> {
  webVersion++;
  const base = path.join(outDir, `web-${process.pid}-${webVersion}`);
  await bundleWeb(base).catch((error) => {
    if (describe(error).includes('"react-dom')) {
      throw new Error(
        'Components rendered by the browser (webComponent, <Lottie>, <Rive>, renderer="browser") ' +
          'need react-dom. Install it with: npm install react-dom',
      );
    }
    throw error;
  });
  const environment = {
    root: pathToFileURL(path.dirname(entry)).href,
    publicDir: pathToFileURL(path.join(root, 'public')).href,
    inputProps: {},
    fontFiles: [],
    googleFonts: [],
    nextHandle: 1,
    onSettled: null,
    cancelled: null,
  };
  fs.writeFileSync(
    `${base}.html`,
    `<!doctype html><html><head><meta charset="utf-8"><style>` +
      `html,body{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:transparent}` +
      `#dmotion-root{position:relative;width:100%;height:100%}</style>` +
      `<script>window.__DMOTION_ENV__=Object.assign(${JSON.stringify(environment)},{pending:new Map()});</script>` +
      `</head><body><div id="dmotion-root"></div>` +
      `<script src="${path.basename(base)}.js"></script></body></html>`,
  );
  // Pages of the previous build may still be open in the browser until the next frame;
  // remove only the ones before that.
  for (const old of webFiles.splice(0, Math.max(webFiles.length - 2, 0))) remove(old);
  webFiles.push(`${base}.js`, `${base}.html`);
  globals.__DMOTION_ENV__.webPage = `${base}.html`;
}

const reloadPlugin: esbuild.Plugin = {
  name: 'dmotion-reload',
  setup(build) {
    build.onEnd(async (result) => {
      if (firstBuild) return;
      if (result.errors.length > 0) {
        send({ type: 'buildError', error: formatBuildErrors(result.errors) });
        return;
      }
      try {
        // Starting the watcher rebuilds once without anything having changed.
        if (fs.readFileSync(outfile, 'utf8') === loadedBundle) return;
        // The browser bundle of the previous build is stale; it is rebuilt when a frame
        // needs it.
        runtime = load();
        send({ type: 'reload' });
      } catch (error) {
        send({ type: 'buildError', error: describe(error) });
      }
    });
  },
};

async function start(): Promise<void> {
  fs.mkdirSync(outDir, { recursive: true });
  const context = await esbuild.context({
    entryPoints: [entry],
    outfile,
    bundle: true,
    platform: 'node',
    format: 'cjs',
    target: 'node18',
    jsx: 'automatic',
    sourcemap: 'linked',
    sourcesContent: false,
    logLevel: 'silent',
    absWorkingDir: root,
    define: { 'process.env.NODE_ENV': mode },
    loader: loaders,
    plugins: [assetsPlugin(false), resolvePlugin, reloadPlugin],
  });
  try {
    await context.rebuild();
    runtime = load();
  } catch (error) {
    send({ type: 'fatal', error: describe(error) });
    await context.dispose();
    process.exitCode = 1;
    cleanup();
    return;
  }
  firstBuild = false;
  if (watch) await context.watch();
  else await context.dispose();
  send({ type: 'ready' });
}

async function handle(message: Record<string, any>): Promise<Record<string, unknown>> {
  if (!runtime) throw new Error('The project is not loaded');
  switch (message.type) {
    case 'compositions':
      return { compositions: runtime.compositions(), fonts: runtime.fonts() };
    case 'resolve':
      return { meta: await runtime.resolve(message.composition, message.props ?? null) };
    case 'bind':
      runtime.bind(message.key, message.composition, message.props ?? {}, message.meta);
      return {};
    case 'frame': {
      let scene = await runtime.frame(message.key, message.frame);
      if (!globals.__DMOTION_ENV__?.webPage && needsWebPage(scene)) {
        // First frame with a web component: build the page, then evaluate the frame
        // again so its layers point at it.
        await buildWeb();
        scene = await runtime.frame(message.key, message.frame);
      }
      return { scene };
    }
    default:
      throw new Error(`Unknown request type ${JSON.stringify(message.type)}`);
  }
}

// Requests are answered strictly in order: a React tree renders one frame at a time.
let queue: Promise<void> = start().catch((error) => {
  send({ type: 'fatal', error: describe(error) });
  process.exitCode = 1;
});

const lines = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
lines.on('line', (line) => {
  if (!line.trim()) return;
  queue = queue.then(async () => {
    let id: unknown;
    try {
      const message = JSON.parse(line);
      id = message.id;
      send({ id, ok: true, ...(await handle(message)) });
    } catch (error) {
      send({ id, ok: false, error: describe(error) });
    }
  });
});

// The renderer closing its end of the pipe means the job is over: answer what is still
// queued, then leave.
lines.on('close', () => {
  void queue.finally(() => {
    cleanup();
    process.exit(process.exitCode ?? 0);
  });
});
process.on('SIGINT', () => {
  cleanup();
  process.exit(130);
});
