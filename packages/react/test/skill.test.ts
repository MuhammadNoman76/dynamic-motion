import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { SKILL_NAME, installSkill, skillCommand } from '../bin/skill.js';

// Tests run from packages/react; the skill lives at the repository root.
const source = path.resolve(process.cwd(), '..', '..', 'skills', SKILL_NAME);
const read = (file: string) => fs.readFileSync(path.join(source, file), 'utf8');

test('the skill has valid metadata', () => {
  const text = read('SKILL.md');
  const frontmatter = /^---\n([\s\S]*?)\n---\n/.exec(text);
  assert.ok(frontmatter, 'SKILL.md starts with YAML frontmatter');
  const name = /^name: (.+)$/m.exec(frontmatter[1]!)?.[1];
  const description = /^description: (.+)$/m.exec(frontmatter[1]!)?.[1] ?? '';
  // The name must match the folder and use only lowercase letters, digits and hyphens.
  assert.equal(name, SKILL_NAME);
  assert.match(name!, /^[a-z0-9]+(-[a-z0-9]+)*$/);
  // The description is what an agent reads to decide whether to load the skill.
  assert.ok(description.length > 80 && description.length <= 1024, `description length ${description.length}`);
  assert.match(description, /video/i);
  assert.match(description, /Use when/);
  // The body stays small; details live in reference files that are loaded on demand.
  assert.ok(text.split('\n').length < 400, 'SKILL.md is short enough to load whole');
});

test('every file the skill links to exists', () => {
  for (const file of ['SKILL.md', 'references/api.md', 'references/recipes.md', 'references/cli.md']) {
    const dir = path.dirname(path.join(source, file));
    for (const [, target] of read(file).matchAll(/\]\((?!https?:|#)([^)#]+)(?:#[^)]*)?\)/g)) {
      assert.ok(fs.existsSync(path.resolve(dir, target!)), `${file} links to missing ${target}`);
    }
  }
});

test('the skill only names things the package exports', async () => {
  const exported = new Set(Object.keys(await import('../src/index.js')));
  const used = new Set<string>();
  for (const file of ['SKILL.md', 'references/api.md', 'references/recipes.md']) {
    for (const [, names] of read(file).matchAll(/import \{([^}]+)\} from 'dynamic-motion'/g)) {
      for (const name of names!.split(',')) used.add(name.trim());
    }
  }
  assert.ok(used.size > 20, 'the examples import from the package');
  for (const name of used) assert.ok(exported.has(name), `the skill imports ${name}, which is not exported`);
});

test('dmotion skill install copies the skill where agents look for it', () => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'dm-skill-'));
  const lines: string[] = [];
  const log = (message: string) => lines.push(message);
  try {
    const cwd = path.join(work, 'project');
    const home = path.join(work, 'home');
    fs.mkdirSync(cwd, { recursive: true });

    assert.equal(skillCommand(['install'], { cwd, home, log, source }), 0);
    const local = path.join(cwd, '.claude', 'skills', SKILL_NAME);
    assert.ok(fs.existsSync(path.join(local, 'SKILL.md')));
    assert.ok(fs.existsSync(path.join(local, 'references', 'recipes.md')));
    assert.match(lines.at(-1)!, /Installed the dynamic-motion skill \(4 files\)/);

    assert.equal(skillCommand(['install', '--global'], { cwd, home, log, source }), 0);
    assert.ok(fs.existsSync(path.join(home, '.claude', 'skills', SKILL_NAME, 'SKILL.md')));

    assert.equal(skillCommand(['install', '--dir', 'agents/skills'], { cwd, home, log, source }), 0);
    assert.ok(fs.existsSync(path.join(cwd, 'agents', 'skills', SKILL_NAME, 'SKILL.md')));

    // Installing again replaces the old copy, including files that no longer exist.
    fs.writeFileSync(path.join(local, 'stale.md'), 'old');
    assert.deepEqual(installSkill(local, source).sort(), ['SKILL.md', 'references/api.md', 'references/cli.md', 'references/recipes.md']);
    assert.equal(fs.existsSync(path.join(local, 'stale.md')), false);

    assert.equal(skillCommand(['path'], { cwd, home, log, source }), 0);
    assert.equal(lines.at(-1), source);
    assert.equal(skillCommand(['install', '--wat'], { cwd, home, log, source }), 1);
    assert.equal(skillCommand(['remove'], { cwd, home, log, source }), 1);
    assert.equal(skillCommand([], { cwd, home, log, source }), 0, 'no action prints the usage');
    assert.equal(skillCommand(['install'], { cwd, home, log, source: null }), 1);
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
});
