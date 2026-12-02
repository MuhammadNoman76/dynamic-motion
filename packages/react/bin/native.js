// Finding the native Dynamic Motion program for the `dmotion` command of this package.
//
// React users should not need a Rust toolchain: when no local build is around, the
// program built for this exact package version is downloaded once from the project's
// GitHub release, checked against a SHA-256 checksum and kept in the user's cache.
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import https from 'node:https';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

/** This file's folder. Unknown when the module is bundled into another format (tests). */
const here = (() => {
  try {
    return path.dirname(fileURLToPath(import.meta.url));
  } catch {
    return process.cwd();
  }
})();

export const REPOSITORY = 'https://github.com/MuhammadNoman76/dynamic-motion';

/** Platforms a program is published for, as `<process.platform>-<process.arch>`. */
export const SUPPORTED = ['win32-x64', 'linux-x64', 'darwin-arm64', 'darwin-x64'];

export function executableName(platform = process.platform) {
  return platform === 'win32' ? 'dmotion.exe' : 'dmotion';
}

/** Name of the release file for a platform: the program, gzip-compressed. */
export function assetName(platform = process.platform, arch = process.arch) {
  return `dmotion-${platform}-${arch}.gz`;
}

/** Where downloads are kept; the same folder the renderer uses for its own cache. */
export function cacheDir(env = process.env, platform = process.platform) {
  if (env.DMOTION_CACHE_DIR) return env.DMOTION_CACHE_DIR;
  if (platform === 'win32' && env.LOCALAPPDATA) return path.join(env.LOCALAPPDATA, 'dynamic-motion');
  if (platform === 'darwin') return path.join(os.homedir(), 'Library', 'Caches', 'dynamic-motion');
  return path.join(env.XDG_CACHE_HOME || path.join(os.homedir(), '.cache'), 'dynamic-motion');
}

/** Read `<sha256>  <file>` lines, the format of `sha256sum`. */
export function parseChecksums(text) {
  const sums = {};
  for (const line of text.split(/\r?\n/)) {
    const match = /^([0-9a-fA-F]{64})\s+\*?(\S+)$/.exec(line.trim());
    if (match) sums[match[2]] = match[1].toLowerCase();
  }
  return sums;
}

/** GET a URL into memory, following redirects (GitHub serves release files through one). */
export function download(url, redirects = 5) {
  return new Promise((resolve, reject) => {
    const client = url.startsWith('http://') ? http : https;
    const request = client.get(url, { headers: { 'User-Agent': 'dynamic-motion' } }, (response) => {
      const status = response.statusCode ?? 0;
      if (status >= 300 && status < 400 && response.headers.location) {
        response.resume();
        if (redirects <= 0) return reject(new Error(`Too many redirects for ${url}`));
        return resolve(download(new URL(response.headers.location, url).href, redirects - 1));
      }
      if (status !== 200) {
        response.resume();
        return reject(new Error(`HTTP ${status} for ${url}`));
      }
      const chunks = [];
      response.on('data', (chunk) => chunks.push(chunk));
      response.on('end', () => resolve(Buffer.concat(chunks)));
      response.on('error', reject);
    });
    request.on('error', reject);
    request.setTimeout(120_000, () => request.destroy(new Error(`Timed out downloading ${url}`)));
  });
}

/** Checksums shipped inside the package (written when a release is published), if any. */
function bundledChecksums() {
  try {
    return JSON.parse(fs.readFileSync(path.join(here, 'checksums.json'), 'utf8'));
  } catch {
    return null;
  }
}

/**
 * The prebuilt program for `version`, downloading it on first use. Returns its path.
 *
 * `base` is where the release files are; `checksums` maps file names to SHA-256 hashes
 * and defaults to the ones shipped with the package, then to the release's `SHA256SUMS`.
 */
export async function fetchNative(options) {
  const {
    version,
    platform = process.platform,
    arch = process.arch,
    cache = cacheDir(),
    base = process.env.DMOTION_RELEASE_BASE || `${REPOSITORY}/releases/download/v${version}`,
    log = (message) => console.error(message),
  } = options;
  const target = path.join(cache, 'bin', version, `${platform}-${arch}`, executableName(platform));
  if (fs.existsSync(target)) return target;

  if (!SUPPORTED.includes(`${platform}-${arch}`) && !options.checksums) {
    throw new Error(`there is no prebuilt program for ${platform}-${arch}`);
  }
  const asset = assetName(platform, arch);
  log(`Downloading the Dynamic Motion renderer ${version} for ${platform}-${arch} (once)...`);
  const root = base.replace(/\/+$/, '');
  const compressed = await download(`${root}/${asset}`);

  // Never run a download that is not the file that was published.
  const checksums =
    options.checksums ?? bundledChecksums() ?? parseChecksums((await download(`${root}/SHA256SUMS`)).toString('utf8'));
  const expected = checksums[asset];
  const actual = createHash('sha256').update(compressed).digest('hex');
  if (!expected) throw new Error(`no checksum is published for ${asset}`);
  if (expected.toLowerCase() !== actual) {
    throw new Error(`checksum mismatch for ${asset}: expected ${expected}, got ${actual}`);
  }

  const program = zlib.gunzipSync(compressed);
  fs.mkdirSync(path.dirname(target), { recursive: true });
  // Write next to the target, then rename, so a half-written file is never run.
  const partial = `${target}.${process.pid}.part`;
  fs.writeFileSync(partial, program, { mode: 0o755 });
  try {
    fs.renameSync(partial, target);
  } catch (error) {
    fs.rmSync(partial, { force: true });
    // Another process finished the same download first.
    if (!fs.existsSync(target)) throw error;
  }
  return target;
}

function isFile(file) {
  try {
    return fs.statSync(file).isFile();
  } catch {
    return false;
  }
}

/** A `dmotion` the user built or installed themselves: in a checkout, on PATH, or via cargo. */
export function localNative(env = process.env) {
  const exe = executableName();
  const candidates = [];
  // A checkout of the repository: the program built next to this package.
  for (const profile of ['release', 'debug']) {
    candidates.push(path.resolve(here, '..', '..', '..', 'target', profile, exe));
  }
  return candidates.find(isFile) ?? null;
}

/** A `dmotion` installed on the machine, possibly of another version. */
export function installedNative(env = process.env) {
  const exe = executableName();
  const candidates = [];
  // Skip node_modules/.bin, where this package's own command lives under the same name.
  for (const dir of (env.PATH ?? '').split(path.delimiter)) {
    if (dir && !dir.replace(/\\/g, '/').includes('node_modules/.bin')) {
      candidates.push(path.join(dir, exe));
    }
  }
  candidates.push(path.join(os.homedir(), '.cargo', 'bin', exe));
  return candidates.find(isFile) ?? null;
}

/**
 * The program to run, in order of preference: `DMOTION_BIN`, a build in the surrounding
 * checkout, the prebuilt one for this package version (downloaded on first use), and
 * finally whatever `dmotion` is installed on the machine.
 */
export async function findNative(version, env = process.env) {
  if (env.DMOTION_BIN) return env.DMOTION_BIN;
  const local = localNative(env);
  if (local) return local;
  try {
    return await fetchNative({ version });
  } catch (error) {
    const installed = installedNative(env);
    if (installed) {
      console.error(`note: using ${installed} (${error.message})`);
      return installed;
    }
    throw new Error(
      `The Dynamic Motion renderer could not be downloaded: ${error.message}\n\n` +
        `Build it yourself instead (needs Rust):\n\n` +
        `    cargo install --git ${REPOSITORY} dm-cli\n\n` +
        `or point DMOTION_BIN at a dmotion executable.`,
    );
  }
}
