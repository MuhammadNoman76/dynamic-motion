//! Image decoding with a shared cache and mip-mapped downscaling.

use dm_scene::{ImageSource, Pixels};
use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia as sk;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    File(PathBuf),
    Ptr(usize),
}

/// A decoded image and its successively halved versions.
pub struct MipImage {
    levels: Vec<Arc<sk::Pixmap>>,
}

impl MipImage {
    fn new(base: sk::Pixmap) -> Self {
        let mut levels = vec![Arc::new(base)];
        loop {
            let last = levels.last().expect("at least one level");
            if last.width() < 32 || last.height() < 32 || levels.len() >= 8 {
                break;
            }
            let next = downsample(last);
            levels.push(Arc::new(next));
        }
        MipImage { levels }
    }

    /// Full resolution size.
    pub fn size(&self) -> (u32, u32) {
        (self.levels[0].width(), self.levels[0].height())
    }

    /// Best level for drawing at `scale` × the full resolution.
    pub fn level_for(&self, scale: f64) -> &Arc<sk::Pixmap> {
        let mut idx = 0;
        let mut s = scale;
        while s < 0.5 && idx + 1 < self.levels.len() {
            s *= 2.0;
            idx += 1;
        }
        &self.levels[idx]
    }
}

/// 2×2 box downsample of a premultiplied pixmap.
fn downsample(p: &sk::Pixmap) -> sk::Pixmap {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let src = p.data();
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..4 {
                let mut sum = 0u32;
                for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let sx = (x * 2 + dx).min(w - 1);
                    let sy = (y * 2 + dy).min(h - 1);
                    sum += src[(sy * w + sx) * 4 + c] as u32;
                }
                out[(y * nw + x) * 4 + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    sk::Pixmap::from_vec(
        out,
        sk::IntSize::from_wh(nw as u32, nh as u32).expect("non-zero"),
    )
    .expect("valid pixmap")
}

/// Convert straight-alpha RGBA to a premultiplied pixmap.
pub fn pixmap_from_rgba(width: u32, height: u32, mut rgba: Vec<u8>) -> Option<sk::Pixmap> {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
    }
    sk::Pixmap::from_vec(rgba, sk::IntSize::from_wh(width, height)?)
}

/// Thread-safe image cache.
#[derive(Default)]
pub struct ImageCache {
    map: RwLock<HashMap<Key, Option<Arc<MipImage>>>>,
    keep_alive: RwLock<Vec<Arc<Pixels>>>,
    warned: RwLock<HashSet<PathBuf>>,
}

impl ImageCache {
    /// The decoded image for `src`. `locate` turns a file source into a local path
    /// (resolving relative paths and downloading URLs); it only runs on a cache miss.
    pub fn get(
        &self,
        src: &ImageSource,
        locate: impl FnOnce(&Path) -> Option<PathBuf>,
    ) -> Option<Arc<MipImage>> {
        let key = match src {
            ImageSource::File(p) => Key::File(p.clone()),
            ImageSource::Pixels(px) => Key::Ptr(Arc::as_ptr(px) as usize),
        };
        if let Some(v) = self.map.read().get(&key) {
            return v.clone();
        }
        let loaded = match src {
            ImageSource::File(p) => locate(p).and_then(|path| match load_file(&path) {
                Ok(p) => Some(Arc::new(MipImage::new(p))),
                Err(e) => {
                    if self.warned.write().insert(path.clone()) {
                        eprintln!("warning: cannot load image {}: {e}", path.display());
                    }
                    None
                }
            }),
            ImageSource::Pixels(px) => {
                self.keep_alive.write().push(px.clone());
                pixmap_from_rgba(px.width, px.height, px.rgba.clone())
                    .map(|p| Arc::new(MipImage::new(p)))
            }
        };
        self.map.write().insert(key, loaded.clone());
        loaded
    }
}

fn load_file(path: &Path) -> anyhow::Result<sk::Pixmap> {
    let img = image::open(path)?.to_rgba8();
    let (w, h) = img.dimensions();
    pixmap_from_rgba(w, h, img.into_raw()).ok_or_else(|| anyhow::anyhow!("empty image"))
}
