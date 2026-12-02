#!/usr/bin/env node
// The `dmotion` command of the npm package: finds (or on first use downloads) the native
// Dynamic Motion program and hands the command line over to it, telling it where this
// SDK lives.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { findNative } from './native.js';
import { skillCommand } from './skill.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const { version } = JSON.parse(fs.readFileSync(path.join(here, '..', 'package.json'), 'utf8'));

// The agent skill ships inside this package; installing it needs no renderer.
if (process.argv[2] === 'skill') {
  process.exit(skillCommand(process.argv.slice(3)));
}

let native;
try {
  native = await findNative(version);
} catch (error) {
  console.error(error.message);
  process.exit(1);
}

const result = spawnSync(native, process.argv.slice(2), {
  stdio: 'inherit',
  env: {
    ...process.env,
    DMOTION_REACT_SERVER: process.env.DMOTION_REACT_SERVER ?? path.resolve(here, '..', 'dist', 'server.js'),
    DMOTION_NODE: process.env.DMOTION_NODE ?? process.execPath,
  },
});
if (result.error) {
  console.error(`Cannot run ${native}: ${result.error.message}`);
  process.exit(1);
}
process.exit(result.status ?? 1);
