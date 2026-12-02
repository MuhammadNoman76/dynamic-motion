// Builds the SDK: dist/index.js (what projects import), dist/server.js (the worker the
// native binary starts) and the type declarations. `--test` builds the test suites.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import * as esbuild from 'esbuild';

const here = path.dirname(fileURLToPath(import.meta.url));
const testing = process.argv.includes('--test');
const common = { bundle: true, logLevel: 'info', absWorkingDir: here, target: 'es2022' };

if (testing) {
  fs.rmSync(path.join(here, 'dist-test'), { recursive: true, force: true });
  const suites = fs.readdirSync(path.join(here, 'test')).filter((f) => /\.test\.tsx?$/.test(f));
  await esbuild.build({
    ...common,
    entryPoints: suites.map((s) => path.join('test', s)),
    outdir: 'dist-test',
    outExtension: { '.js': '.cjs' },
    platform: 'node',
    format: 'cjs',
    jsx: 'automatic',
    sourcemap: 'inline',
    // The tests never start the Rive runtime; its WebAssembly file is not needed.
    loader: { '.wasm': 'empty' },
    define: { 'process.env.NODE_ENV': '"development"' },
  });
} else {
  fs.rmSync(path.join(here, 'dist'), { recursive: true, force: true });
  await esbuild.build({
    ...common,
    entryPoints: ['src/index.ts'],
    outfile: 'dist/index.js',
    platform: 'neutral',
    format: 'esm',
    jsx: 'automatic',
    mainFields: ['module', 'main'],
    // Resolved when a project is bundled, so the project's own React is used.
    external: [
      'react', 'react/*', 'react-reconciler', 'react-reconciler/*', 'scheduler',
      // Loaded on demand by the ready-made components; projects install what they use.
      'lottie-web', 'three', '@rive-app/canvas', '@rive-app/canvas/*',
    ],
  });
  await esbuild.build({
    ...common,
    entryPoints: ['src/server.ts'],
    outfile: 'dist/server.js',
    platform: 'node',
    format: 'esm',
    target: 'node18',
    external: ['esbuild'],
  });
  // The agent skill lives at the repository root; the package ships a copy.
  fs.rmSync(path.join(here, 'skills'), { recursive: true, force: true });
  fs.cpSync(path.join(here, '..', '..', 'skills', 'dynamic-motion'), path.join(here, 'skills', 'dynamic-motion'), {
    recursive: true,
  });
  const tsc = path.join(here, 'node_modules', 'typescript', 'bin', 'tsc');
  execFileSync(process.execPath, [tsc, '-p', 'tsconfig.build.json'], { cwd: here, stdio: 'inherit' });
}
