function hash(seed: string): number {
  // FNV-1a over UTF-16 code units, then a finalizer for good bit spread.
  let h = 0x811c9dc5;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  h ^= h >>> 16;
  h = Math.imul(h, 0x85ebca6b);
  h ^= h >>> 13;
  h = Math.imul(h, 0xc2b2ae35);
  h ^= h >>> 16;
  return h >>> 0;
}

/**
 * A deterministic pseudo-random number in `[0, 1)`. The same seed always gives the same
 * number, on every machine and on every frame, which keeps renders reproducible. Pass
 * `null` for a real random number.
 *
 * ```ts
 * const x = random(`star-${i}-x`) * width;
 * ```
 */
export function random(seed: number | string | null): number {
  if (seed === null) return Math.random();
  return hash(typeof seed === 'number' ? `n:${seed}` : `s:${seed}`) / 4294967296;
}

/** A deterministic number in `[min, max)`. */
export function randomRange(seed: number | string, min: number, max: number): number {
  return min + random(seed) * (max - min);
}

const permutations = new Map<string, Uint8Array>();

function permutation(seed: number | string): Uint8Array {
  const key = String(seed);
  let p = permutations.get(key);
  if (p) return p;
  p = new Uint8Array(512);
  const base = Array.from({ length: 256 }, (_, i) => i);
  for (let i = 255; i > 0; i--) {
    const j = Math.floor(random(`${key}:${i}`) * (i + 1));
    [base[i], base[j]] = [base[j]!, base[i]!];
  }
  for (let i = 0; i < 512; i++) p[i] = base[i & 255]!;
  if (permutations.size > 64) permutations.clear();
  permutations.set(key, p);
  return p;
}

const fade = (t: number) => t * t * t * (t * (t * 6 - 15) + 10);
const mix = (a: number, b: number, t: number) => a + (b - a) * t;

function grad(hashValue: number, x: number, y: number, z: number): number {
  const h = hashValue & 15;
  const u = h < 8 ? x : y;
  const v = h < 4 ? y : h === 12 || h === 14 ? x : z;
  return ((h & 1) === 0 ? u : -u) + ((h & 2) === 0 ? v : -v);
}

/**
 * Smooth 3D gradient noise in roughly `[-1, 1]`. Use the third axis as time for organic,
 * continuously evolving motion.
 */
export function noise3D(seed: number | string, x: number, y: number, z: number): number {
  const p = permutation(seed);
  const xi = Math.floor(x) & 255;
  const yi = Math.floor(y) & 255;
  const zi = Math.floor(z) & 255;
  const xf = x - Math.floor(x);
  const yf = y - Math.floor(y);
  const zf = z - Math.floor(z);
  const u = fade(xf);
  const v = fade(yf);
  const w = fade(zf);
  const a = p[xi]! + yi;
  const aa = p[a]! + zi;
  const ab = p[a + 1]! + zi;
  const b = p[xi + 1]! + yi;
  const ba = p[b]! + zi;
  const bb = p[b + 1]! + zi;
  return mix(
    mix(
      mix(grad(p[aa]!, xf, yf, zf), grad(p[ba]!, xf - 1, yf, zf), u),
      mix(grad(p[ab]!, xf, yf - 1, zf), grad(p[bb]!, xf - 1, yf - 1, zf), u),
      v,
    ),
    mix(
      mix(grad(p[aa + 1]!, xf, yf, zf - 1), grad(p[ba + 1]!, xf - 1, yf, zf - 1), u),
      mix(grad(p[ab + 1]!, xf, yf - 1, zf - 1), grad(p[bb + 1]!, xf - 1, yf - 1, zf - 1), u),
      v,
    ),
    w,
  );
}

/** Smooth 2D gradient noise in roughly `[-1, 1]`. */
export function noise2D(seed: number | string, x: number, y: number): number {
  return noise3D(seed, x, y, 0.5);
}
