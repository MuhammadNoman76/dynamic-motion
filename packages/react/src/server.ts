/**
 * The worker the `dmotion` binary starts for React/TypeScript projects.
 *
 * It bundles the entry file with esbuild, loads the bundle and then answers requests
 * (newline-delimited JSON on stdin/stdout): list the compositions, resolve metadata,
 * evaluate a frame into a scene description. Pixels are never produced here.
 */
import { createRequire } from 'node:module';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { fileURLToPath } from 'node:url';
import * as esbuild from 'esbuild';
import type { Runtime } from './runtime.js';

const ASSETS =
  /\.(png|jpe?g|webp|gif|avif|bmp|svg|mp4|mov|webm|mkv|m4v|mp3|wav|aac|m4a|ogg|flac|opus|ttf|otf|ttc|woff2?)$/i;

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

function describe(error: unknown): string {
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
  const runtime = globals.__DMOTION_RUNTIME__ as Runtime | undefined;
  if (!runtime) {
    throw new Error(
      `${path.relative(process.cwd(), entry) || entry} did not call registerRoot(). ` +
        `Import it from '@dynamic-motion/react' and pass the component that renders your <Composition>s.`,
    );
  }
  return runtime;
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

let runtime: Runtime | null = null;
let firstBuild = true;

const plugins: esbuild.Plugin[] = [
  {
    // `import logo from './logo.png'` gives the file's path, ready for `src`.
    name: 'dmotion-assets',
    setup(build) {
      build.onLoad({ filter: ASSETS }, (args) => ({
        contents: `module.exports = ${JSON.stringify(args.path)};`,
        loader: 'js',
      }));
    },
  },
  {
    // One copy of React, the project's, no matter where the SDK itself is installed.
    name: 'dmotion-resolve',
    setup(build) {
      build.onResolve({ filter: /^(react|react\/.*|@dynamic-motion\/react)$/ }, async (args) => {
        if (args.pluginData?.dmotion) return undefined;
        const options = { kind: args.kind, pluginData: { dmotion: true } };
        const fromProject = await build.resolve(args.path, { ...options, resolveDir: root });
        if (fromProject.errors.length === 0) return fromProject;
        // Projects without their own node_modules use the SDK's copies.
        if (args.path === '@dynamic-motion/react') return { path: path.join(sdkDir, 'index.js') };
        const fromSdk = await build.resolve(args.path, { ...options, resolveDir: sdkDir });
        return fromSdk.errors.length === 0 ? fromSdk : undefined;
      });
    },
  },
  {
    name: 'dmotion-reload',
    setup(build) {
      build.onEnd((result) => {
        if (firstBuild) return;
        if (result.errors.length > 0) {
          send({ type: 'buildError', error: formatBuildErrors(result.errors) });
          return;
        }
        try {
          // Starting the watcher rebuilds once without anything having changed.
          if (fs.readFileSync(outfile, 'utf8') === loadedBundle) return;
          runtime = load();
          send({ type: 'reload' });
        } catch (error) {
          send({ type: 'buildError', error: describe(error) });
        }
      });
    },
  },
];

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
    define: { 'process.env.NODE_ENV': watch ? '"development"' : '"production"' },
    loader: { '.css': 'text', '.html': 'text', '.txt': 'text', '.glsl': 'text' },
    plugins,
  });
  try {
    await context.rebuild();
    runtime = load();
  } catch (error) {
    const failure = error as esbuild.BuildFailure;
    const text = Array.isArray(failure.errors) ? formatBuildErrors(failure.errors) : describe(error);
    send({ type: 'fatal', error: text });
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

function cleanup(): void {
  for (const file of [outfile, `${outfile}.map`]) {
    try {
      fs.unlinkSync(file);
    } catch {
      // Already gone.
    }
  }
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
    case 'frame':
      return { scene: await runtime.frame(message.key, message.frame) };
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
