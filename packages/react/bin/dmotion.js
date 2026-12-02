#!/usr/bin/env node
// `dmotion` as an npm script: finds the native Dynamic Motion program and hands the
// command line over to it, telling it where this SDK lives.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const exe = process.platform === 'win32' ? 'dmotion.exe' : 'dmotion';

function findNative() {
  if (process.env.DMOTION_BIN) return process.env.DMOTION_BIN;
  const candidates = [];
  // A checkout of the repository: use the binary built next to this package.
  for (const profile of ['release', 'debug']) {
    candidates.push(path.resolve(here, '..', '..', '..', 'target', profile, exe));
  }
  // Skip node_modules/.bin, where this very script is installed under the same name.
  for (const dir of (process.env.PATH ?? '').split(path.delimiter)) {
    if (dir && !dir.replace(/\\/g, '/').includes('node_modules/.bin')) {
      candidates.push(path.join(dir, exe));
    }
  }
  candidates.push(path.join(os.homedir(), '.cargo', 'bin', exe));
  return candidates.find((c) => {
    try {
      return fs.statSync(c).isFile();
    } catch {
      return false;
    }
  });
}

const native = findNative();
if (!native) {
  console.error(
    'The Dynamic Motion renderer is not installed. Install it with:\n\n' +
      '    cargo install --git https://github.com/MuhammadNoman76/dynamic-motion dm-cli\n\n' +
      'or point DMOTION_BIN at the dmotion executable.',
  );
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
