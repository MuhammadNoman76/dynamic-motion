import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import zlib from 'node:zlib';
import { assetName, cacheDir, executableName, fetchNative, parseChecksums } from '../bin/native.js';

test('release files are named after the platform', () => {
  assert.equal(assetName('win32', 'x64'), 'dmotion-win32-x64.gz');
  assert.equal(assetName('darwin', 'arm64'), 'dmotion-darwin-arm64.gz');
  assert.equal(executableName('win32'), 'dmotion.exe');
  assert.equal(executableName('linux'), 'dmotion');
});

test('downloads live in the per-user cache', () => {
  assert.equal(cacheDir({ DMOTION_CACHE_DIR: '/custom' }, 'linux'), '/custom');
  assert.equal(cacheDir({ LOCALAPPDATA: 'C:\\Users\\me\\AppData\\Local' }, 'win32'), path.join('C:\\Users\\me\\AppData\\Local', 'dynamic-motion'));
  assert.equal(cacheDir({ XDG_CACHE_HOME: '/x' }, 'linux'), path.join('/x', 'dynamic-motion'));
  assert.equal(cacheDir({}, 'linux'), path.join(os.homedir(), '.cache', 'dynamic-motion'));
  assert.equal(cacheDir({}, 'darwin'), path.join(os.homedir(), 'Library', 'Caches', 'dynamic-motion'));
});

test('checksum files are parsed', () => {
  const a = 'a'.repeat(64);
  const b = 'B'.repeat(64);
  assert.deepEqual(parseChecksums(`${a}  dmotion-linux-x64.gz\r\n${b} *dmotion-win32-x64.gz\nnot a line\n`), {
    'dmotion-linux-x64.gz': a,
    'dmotion-win32-x64.gz': b.toLowerCase(),
  });
});

/** A stand-in for the release: serves files and counts requests. */
async function withServer<T>(
  files: Record<string, Buffer | string>,
  run: (base: string, hits: string[]) => Promise<T>,
): Promise<T> {
  const hits: string[] = [];
  const server = http.createServer((request, response) => {
    const url = request.url ?? '';
    hits.push(url);
    if (url.startsWith('/moved/')) {
      response.writeHead(302, { Location: url.replace('/moved/', '/files/') }).end();
      return;
    }
    const body = files[url.replace('/files/', '')];
    if (body === undefined) {
      response.writeHead(404).end('missing');
      return;
    }
    response.writeHead(200).end(body);
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as { port: number };
  try {
    return await run(`http://127.0.0.1:${port}`, hits);
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
}

test('the program is downloaded once, verified and cached', async () => {
  const program = Buffer.from('#!/bin/sh\necho pretend this is the renderer\n');
  const compressed = zlib.gzipSync(program);
  const sum = createHash('sha256').update(compressed).digest('hex');
  const asset = assetName('linux', 'x64');
  const cache = fs.mkdtempSync(path.join(os.tmpdir(), 'dm-native-'));
  const quiet = () => {};
  try {
    await withServer({ [asset]: compressed, SHA256SUMS: `${sum}  ${asset}\n` }, async (base, hits) => {
      // Through a redirect, like GitHub's release downloads, with the published checksums.
      const options = { version: '9.9.9', platform: 'linux', arch: 'x64', cache, base: `${base}/moved`, log: quiet };
      const file = await fetchNative(options);
      assert.equal(file, path.join(cache, 'bin', '9.9.9', 'linux-x64', 'dmotion'));
      assert.deepEqual(fs.readFileSync(file), program);
      assert.ok(hits.includes(`/files/${asset}`) && hits.includes('/files/SHA256SUMS'));

      // The second time nothing is downloaded.
      hits.length = 0;
      assert.equal(await fetchNative(options), file);
      assert.deepEqual(hits, []);

      // A file that does not match its checksum is refused and nothing is left behind.
      const tampered = { ...options, version: '9.9.8', checksums: { [asset]: 'f'.repeat(64) } };
      await assert.rejects(fetchNative(tampered), /checksum mismatch/);
      assert.equal(fs.existsSync(path.join(cache, 'bin', '9.9.8')), false);

      // Checksums given directly (the ones shipped in the package) are used as they are.
      hits.length = 0;
      const pinned = await fetchNative({ ...options, version: '9.9.7', base: `${base}/files`, checksums: { [asset]: sum } });
      assert.deepEqual(fs.readFileSync(pinned), program);
      assert.deepEqual(hits, [`/files/${asset}`], 'no checksum file is fetched');

      // Platforms without a build, and missing releases, fail with a reason.
      await assert.rejects(fetchNative({ ...options, version: '1.0.0', platform: 'sunos', arch: 'sparc' }), /no prebuilt program for sunos-sparc/);
      await assert.rejects(fetchNative({ ...options, version: '1.0.0', arch: 'arm64' }), /no prebuilt program|HTTP 404/);
      await assert.rejects(fetchNative({ ...options, version: '1.0.1', platform: 'win32' }), /HTTP 404/);
    });
  } finally {
    fs.rmSync(cache, { recursive: true, force: true });
  }
});
