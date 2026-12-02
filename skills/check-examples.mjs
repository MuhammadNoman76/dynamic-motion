// Renders every example in the agent skill, so what the skill teaches is known to work.
//
//   node skills/check-examples.mjs [--keep]
//
// Recipes are the `tsx` blocks in references/recipes.md that start with a line like
//   // recipe: Name 1920x1080 30fps 90f needs=audio
// Each one is rendered as a still in the middle of its timeline. The minimal project in
// SKILL.md is rendered too. Needs a built SDK (packages/react/dist) and a dmotion binary
// (DMOTION_BIN, or target/release). Recipes that need FFmpeg-made assets are skipped
// when FFmpeg is missing.
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '..');
const skill = path.join(here, 'dynamic-motion');
const exe = process.platform === 'win32' ? 'dmotion.exe' : 'dmotion';
const dmotion =
  process.env.DMOTION_BIN ??
  ['release', 'debug'].map((p) => path.join(repo, 'target', p, exe)).find((p) => fs.existsSync(p));
if (!dmotion) throw new Error('No dmotion binary: build it (cargo build --release -p dm-cli) or set DMOTION_BIN');
const server = path.join(repo, 'packages', 'react', 'dist', 'server.js');
if (!fs.existsSync(server)) throw new Error('Build the SDK first: cd packages/react && npm run build');

function blocks(file) {
  const text = fs.readFileSync(file, 'utf8');
  return [...text.matchAll(/```tsx\n([\s\S]*?)```/g)].map((m) => m[1]);
}

const recipes = [];
for (const code of blocks(path.join(skill, 'references', 'recipes.md'))) {
  const m = /^\/\/ recipe: (\w+) (\d+)x(\d+) (\d+)fps (\d+)f(?: needs=([\w,]+))?/.exec(code);
  if (!m) continue;
  recipes.push({
    name: m[1],
    width: +m[2],
    height: +m[3],
    fps: +m[4],
    frames: +m[5],
    needs: (m[6] ?? '').split(',').filter(Boolean),
    code,
  });
}
if (recipes.length === 0) throw new Error('No recipes found in references/recipes.md');

const project = fs.mkdtempSync(path.join(os.tmpdir(), 'dm-skill-check-'));
fs.mkdirSync(path.join(project, 'src'), { recursive: true });
fs.mkdirSync(path.join(project, 'public'), { recursive: true });
fs.writeFileSync(path.join(project, 'package.json'), '{ "name": "skill-check", "private": true, "type": "module" }\n');

// Stand-ins for the user's own media.
const ffmpeg = spawnSync('ffmpeg', ['-version'], { stdio: 'ignore' }).status === 0;
if (ffmpeg) {
  const make = (...args) => execFileSync('ffmpeg', ['-y', '-v', 'error', ...args], { stdio: 'inherit' });
  make('-f', 'lavfi', '-i', 'testsrc2=s=1280x720:d=1', '-frames:v', '1', path.join(project, 'public', 'photo.png'));
  make('-f', 'lavfi', '-i', 'sine=frequency=330:duration=6', path.join(project, 'public', 'voice.wav'));
  make('-f', 'lavfi', '-i', 'sine=frequency=110:duration=6', path.join(project, 'public', 'music.wav'));
}

const runnable = recipes.filter((r) => ffmpeg || !r.needs.some((n) => n === 'audio' || n === 'image'));
for (const r of runnable) fs.writeFileSync(path.join(project, 'src', `${r.name}.tsx`), r.code);
fs.writeFileSync(
  path.join(project, 'src', 'index.tsx'),
  [
    `import { Composition, registerRoot } from 'dynamic-motion';`,
    ...runnable.map((r) => `import { ${r.name} } from './${r.name}';`),
    `registerRoot(() => (`,
    `  <>`,
    ...runnable.map(
      (r) =>
        `    <Composition id="${r.name}" component={${r.name}} width={${r.width}} height={${r.height}} fps={${r.fps}} durationInFrames={${r.frames}} />`,
    ),
    `  </>`,
    `));`,
    '',
  ].join('\n'),
);

// The minimal project from SKILL.md is its own entry file.
const minimal = blocks(path.join(skill, 'SKILL.md')).find((code) => code.includes('registerRoot('));
if (!minimal) throw new Error('SKILL.md has no minimal project');
fs.writeFileSync(path.join(project, 'src', 'minimal.tsx'), minimal);

const env = { ...process.env, DMOTION_REACT_SERVER: server };
let failed = 0;
function still(entry, id, frame, label) {
  const out = path.join(project, 'out', `${label}.png`);
  const run = spawnSync(dmotion, ['still', path.join('src', entry), id, '--frame', String(frame), '--scale', '0.5', '-o', out], {
    cwd: project,
    env,
    encoding: 'utf8',
  });
  const ok = run.status === 0 && fs.existsSync(out) && fs.statSync(out).size > 0;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${label} (frame ${frame})`);
  if (!ok) {
    failed++;
    console.log((run.stderr || run.stdout || '').trim().split('\n').slice(-6).join('\n'));
  }
}

still('minimal.tsx', 'Intro', 45, 'SKILL.md minimal project');
for (const r of runnable) still('index.tsx', r.name, Math.floor(r.frames / 2), r.name);
for (const r of recipes.filter((x) => !runnable.includes(x))) console.log(`skip ${r.name} (needs FFmpeg)`);

console.log(`\n${runnable.length + 1 - failed} of ${runnable.length + 1} examples rendered. Output: ${path.join(project, 'out')}`);
if (failed === 0 && !process.argv.includes('--keep')) fs.rmSync(project, { recursive: true, force: true });
process.exit(failed === 0 ? 0 : 1);
