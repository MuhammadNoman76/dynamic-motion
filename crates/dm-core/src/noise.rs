//! Deterministic randomness and gradient noise for organic motion.
//!
//! Everything is a pure function of its seed and inputs, so frames can be rendered in any
//! order on any thread and still match exactly.

/// Anything usable as a random seed.
pub trait Seed {
    fn seed_u64(&self) -> u64;
}

impl Seed for u64 {
    fn seed_u64(&self) -> u64 {
        *self
    }
}
impl Seed for u32 {
    fn seed_u64(&self) -> u64 {
        *self as u64
    }
}
impl Seed for i32 {
    fn seed_u64(&self) -> u64 {
        *self as i64 as u64
    }
}
impl Seed for i64 {
    fn seed_u64(&self) -> u64 {
        *self as u64
    }
}
impl Seed for usize {
    fn seed_u64(&self) -> u64 {
        *self as u64
    }
}
impl Seed for f64 {
    fn seed_u64(&self) -> u64 {
        self.to_bits()
    }
}
impl Seed for str {
    fn seed_u64(&self) -> u64 {
        // FNV-1a: stable across platforms and releases.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }
}
impl Seed for &str {
    fn seed_u64(&self) -> u64 {
        (*self).seed_u64()
    }
}
impl Seed for String {
    fn seed_u64(&self) -> u64 {
        self.as_str().seed_u64()
    }
}
impl<A: Seed, B: Seed> Seed for (A, B) {
    fn seed_u64(&self) -> u64 {
        mix(self.0.seed_u64() ^ mix(self.1.seed_u64().wrapping_add(0x9e37_79b9_7f4a_7c15)))
    }
}

#[inline]
fn mix(mut z: u64) -> u64 {
    // splitmix64 finaliser
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Deterministic pseudo-random number in `[0, 1)` for a seed.
///
/// ```
/// use dm_core::random;
/// assert_eq!(random("particle-1"), random("particle-1"));
/// ```
pub fn random<S: Seed + ?Sized>(seed: &S) -> f64 {
    (mix(seed.seed_u64()) >> 11) as f64 / (1u64 << 53) as f64
}

/// Deterministic pseudo-random number in `[min, max)`.
pub fn random_range<S: Seed + ?Sized>(seed: &S, min: f64, max: f64) -> f64 {
    min + (max - min) * random(seed)
}

#[inline]
fn hash3(seed: u64, x: i64, y: i64, z: i64) -> u64 {
    let mut h = mix(seed);
    h = mix(h ^ (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    h = mix(h ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    mix(h ^ (z as u64).wrapping_mul(0x1656_67b1_9e37_79f9))
}

#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn grad2(h: u64, x: f64, y: f64) -> f64 {
    let angle = (h >> 11) as f64 / (1u64 << 53) as f64 * std::f64::consts::TAU;
    x * angle.cos() + y * angle.sin()
}

const GRAD3: [[f64; 3]; 12] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
];

#[inline]
fn grad3(h: u64, x: f64, y: f64, z: f64) -> f64 {
    let g = GRAD3[(h % 12) as usize];
    g[0] * x + g[1] * y + g[2] * z
}

/// 2D gradient (Perlin) noise in roughly `[-1, 1]`.
pub fn noise2d<S: Seed + ?Sized>(seed: &S, x: f64, y: f64) -> f64 {
    let s = seed.seed_u64();
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i64, y0 as i64);
    let n00 = grad2(hash3(s, ix, iy, 0), fx, fy);
    let n10 = grad2(hash3(s, ix + 1, iy, 0), fx - 1.0, fy);
    let n01 = grad2(hash3(s, ix, iy + 1, 0), fx, fy - 1.0);
    let n11 = grad2(hash3(s, ix + 1, iy + 1, 0), fx - 1.0, fy - 1.0);
    let (u, v) = (fade(fx), fade(fy));
    let nx0 = n00 + u * (n10 - n00);
    let nx1 = n01 + u * (n11 - n01);
    ((nx0 + v * (nx1 - nx0)) * std::f64::consts::SQRT_2).clamp(-1.0, 1.0)
}

/// 3D gradient (Perlin) noise in roughly `[-1, 1]`. Use time as the third axis for smooth
/// evolving 2D fields.
pub fn noise3d<S: Seed + ?Sized>(seed: &S, x: f64, y: f64, z: f64) -> f64 {
    let s = seed.seed_u64();
    let (x0, y0, z0) = (x.floor(), y.floor(), z.floor());
    let (fx, fy, fz) = (x - x0, y - y0, z - z0);
    let (ix, iy, iz) = (x0 as i64, y0 as i64, z0 as i64);
    let g = |dx: i64, dy: i64, dz: i64| {
        grad3(
            hash3(s, ix + dx, iy + dy, iz + dz),
            fx - dx as f64,
            fy - dy as f64,
            fz - dz as f64,
        )
    };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let l = |a: f64, b: f64, t: f64| a + t * (b - a);
    let x00 = l(g(0, 0, 0), g(1, 0, 0), u);
    let x10 = l(g(0, 1, 0), g(1, 1, 0), u);
    let x01 = l(g(0, 0, 1), g(1, 0, 1), u);
    let x11 = l(g(0, 1, 1), g(1, 1, 1), u);
    let y0 = l(x00, x10, v);
    let y1 = l(x01, x11, v);
    l(y0, y1, w).clamp(-1.0, 1.0)
}

/// Fractal Brownian motion: layered 2D noise for richer textures and wobbles.
pub fn fbm2d<S: Seed + ?Sized>(seed: &S, x: f64, y: f64, octaves: u32) -> f64 {
    let s = seed.seed_u64();
    let (mut amp, mut freq, mut sum, mut norm) = (1.0, 1.0, 0.0, 0.0);
    for o in 0..octaves.max(1) {
        sum += amp * noise2d(&(s, o as u64), x * freq, y * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_is_deterministic_and_in_range() {
        for i in 0..1000u64 {
            let r = random(&i);
            assert!((0.0..1.0).contains(&r));
            assert_eq!(r, random(&i));
        }
        assert_ne!(random("a"), random("b"));
    }

    #[test]
    fn noise_is_continuous_and_bounded() {
        let mut prev = noise2d("n", 0.0, 0.0);
        for i in 1..1000 {
            let x = i as f64 * 0.01;
            let v = noise2d("n", x, 0.37);
            assert!((-1.0..=1.0).contains(&v));
            assert!((v - prev).abs() < 0.1, "jump at {x}");
            prev = v;
        }
        let v = noise3d(&7u64, 1.3, 2.7, 0.5);
        assert!((-1.0..=1.0).contains(&v));
    }

    #[test]
    fn noise_zero_at_lattice() {
        assert!(noise2d("z", 3.0, 4.0).abs() < 1e-12);
    }
}
