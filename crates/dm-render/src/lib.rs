//! # dm-render
//!
//! A native, multi-threaded CPU rasterizer for Dynamic Motion scenes, built on
//! [tiny-skia](https://github.com/linebender/tiny-skia). No browser, no GPU required:
//! deterministic pixels on every machine.
//!
//! Features: anti-aliased vector shapes, gradients, trim paths, real text shaping with
//! font fallback, images with mip-mapping, frame-accurate video via FFmpeg, gaussian
//! blur, drop shadows, glows, color grading, track mattes, blend modes, resolution
//! scaling and true sub-frame motion blur. Images, videos and fonts can be URLs (cached
//! downloads), fonts can come from Google Fonts, and HTML layers are captured from a
//! locally installed browser and composited like any other layer.

mod convert;
pub mod effects;
mod fastfill;
pub mod fonts;
#[cfg(feature = "html")]
mod html;
pub mod images;
mod raster;
pub mod text_layout;
pub mod video;

use dm_scene::{Node, Resolved, TextStyle};
use fonts::FontSystem;
use images::ImageCache;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use text_layout::TextLayout;
use video::VideoCache;

pub use tiny_skia::Pixmap;

/// Temporal super-sampling motion blur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionBlur {
    /// Sub-frames rendered and averaged per output frame.
    pub samples: u32,
    /// Shutter angle in degrees (180° is the cinematic standard).
    pub shutter_angle: f64,
}

impl Default for MotionBlur {
    fn default() -> Self {
        MotionBlur {
            samples: 8,
            shutter_angle: 180.0,
        }
    }
}

/// Renderer settings.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderOptions {
    /// Output resolution multiplier (`0.5` for fast previews, `2.0` for 4K from a 1080p
    /// composition - everything is vector so it stays crisp).
    pub scale: f64,
    pub motion_blur: Option<MotionBlur>,
    /// Base directory for relative asset paths (images, videos, fonts).
    pub asset_root: Option<PathBuf>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            scale: 1.0,
            motion_blur: None,
            asset_root: None,
        }
    }
}

/// Resolve a possibly relative asset path against an asset root. URLs are left alone;
/// use [`Renderer::asset`] to get a local file for those.
pub fn resolve_path(p: &Path, root: Option<&Path>) -> PathBuf {
    if dm_assets::path_is_url(p) {
        return p.to_path_buf();
    }
    match root {
        Some(r) if p.is_relative() => r.join(p),
        _ => p.to_path_buf(),
    }
}

/// Renders nodes and compositions to pixmaps. Cheap to share across threads (`&Renderer`
/// is `Sync`); caches fonts, text layouts, images and video decoders.
pub struct Renderer {
    pub options: RenderOptions,
    fonts: Arc<FontSystem>,
    images: ImageCache,
    videos: VideoCache,
    layouts: Mutex<HashMap<u64, Arc<TextLayout>>>,
    /// Remote sources that were already downloaded (or failed to).
    assets: Mutex<HashMap<PathBuf, Option<PathBuf>>>,
    #[cfg(feature = "html")]
    html: html::HtmlCache,
    /// The first problem that made a frame incomplete.
    error: Mutex<Option<String>>,
}

impl Renderer {
    /// A renderer with system fonts loaded.
    pub fn new(options: RenderOptions) -> Self {
        Renderer::with_fonts(options, Arc::new(FontSystem::new()))
    }

    /// A renderer sharing an existing font system.
    pub fn with_fonts(options: RenderOptions, fonts: Arc<FontSystem>) -> Self {
        Renderer {
            options,
            fonts,
            images: ImageCache::default(),
            videos: VideoCache::default(),
            layouts: Mutex::new(HashMap::new()),
            assets: Mutex::new(HashMap::new()),
            #[cfg(feature = "html")]
            html: html::HtmlCache::default(),
            error: Mutex::new(None),
        }
    }

    /// The local file for an asset source: relative paths are joined onto the asset root
    /// and URLs are downloaded once into the cache. `None` when a download failed.
    pub fn asset(&self, src: &Path) -> Option<PathBuf> {
        let root = self.options.asset_root.as_deref();
        if !dm_assets::path_is_url(src) {
            return Some(resolve_path(src, root));
        }
        if let Some(found) = self.assets.lock().get(src) {
            return found.clone();
        }
        let found = match dm_assets::locate(src, root) {
            Ok(p) => Some(p),
            Err(e) => {
                self.fail(format!("{e:#}"));
                None
            }
        };
        self.assets.lock().insert(src.to_path_buf(), found.clone());
        found
    }

    /// Record a problem that left a frame incomplete (a failed download, a browser that
    /// could not be started). The first one is kept and reported once.
    pub fn fail(&self, message: String) {
        let mut slot = self.error.lock();
        if slot.is_none() {
            eprintln!("error: {message}");
            *slot = Some(message);
        }
    }

    /// The sounds an HTML layer's page declares at the layer's frame (see
    /// [`dm_scene::HtmlNode::sound`]). Asks the browser; problems are recorded like
    /// drawing problems are.
    pub fn html_sounds(&self, node: &dm_scene::HtmlNode) -> Vec<dm_scene::AudioEmitter> {
        #[cfg(feature = "html")]
        {
            let root = self.options.asset_root.as_deref();
            match html::sounds(node, self.options.scale, root) {
                Ok(list) => list
                    .into_iter()
                    .map(|s| dm_scene::AudioEmitter {
                        src: PathBuf::from(s.src),
                        time: s.time,
                        volume: s.volume,
                        playback_rate: s.playback_rate,
                    })
                    .collect(),
                Err(e) => {
                    self.fail(e);
                    Vec::new()
                }
            }
        }
        #[cfg(not(feature = "html"))]
        {
            let _ = node;
            Vec::new()
        }
    }

    /// Take the first problem that left a frame incomplete since the last call. Exports
    /// check this so a video with a missing layer is an error instead of a surprise.
    pub fn take_error(&self) -> Option<String> {
        self.error.lock().take()
    }

    pub fn fonts(&self) -> &Arc<FontSystem> {
        &self.fonts
    }

    /// Load the fonts a composition asks for: files, directories, URLs and Google Fonts.
    pub fn prepare(&self, comp: &Resolved) -> anyhow::Result<()> {
        for f in &comp.fonts {
            let Some(p) = self.asset(f) else {
                anyhow::bail!("cannot load font {}", f.display());
            };
            if p.is_dir() {
                self.fonts.load_dir(&p);
            } else {
                self.fonts.load_file(&p)?;
            }
        }
        for g in &comp.google_fonts {
            for file in dm_assets::google_font(&g.family, &g.weights, g.italic)? {
                self.fonts.load_file(&file)?;
            }
        }
        Ok(())
    }

    /// Output size in pixels for a composition.
    pub fn output_size(&self, comp: &Resolved) -> (u32, u32) {
        let s = self.options.scale;
        (
            ((comp.meta.width as f64 * s).round() as u32).max(1),
            ((comp.meta.height as f64 * s).round() as u32).max(1),
        )
    }

    /// Render a frame of a composition, with motion blur if enabled.
    pub fn render(&self, comp: &Resolved, frame: f64) -> Pixmap {
        match self.options.motion_blur {
            Some(mb) if mb.samples > 1 && mb.shutter_angle > 0.0 => {
                self.render_motion_blur(comp, frame, mb)
            }
            _ => self.render_exact(comp, frame),
        }
    }

    /// Render a single instant (no motion blur).
    pub fn render_exact(&self, comp: &Resolved, frame: f64) -> Pixmap {
        let (w, h) = self.output_size(comp);
        let node = comp.node_at(frame);
        self.render_node(&node, w, h, comp.meta.background, comp.meta.fps)
    }

    fn render_motion_blur(&self, comp: &Resolved, frame: f64, mb: MotionBlur) -> Pixmap {
        let n = mb.samples.min(64);
        let shutter = (mb.shutter_angle / 360.0).clamp(0.0, 2.0);
        let (w, h) = self.output_size(comp);
        let mut acc = vec![0u32; (w * h * 4) as usize];
        for i in 0..n {
            let t = frame + shutter * ((i as f64 + 0.5) / n as f64 - 0.5);
            let p = self.render_exact(comp, t);
            for (a, v) in acc.iter_mut().zip(p.data()) {
                *a += *v as u32;
            }
        }
        let half = n / 2;
        let data: Vec<u8> = acc.into_iter().map(|a| ((a + half) / n) as u8).collect();
        Pixmap::from_vec(
            data,
            tiny_skia::IntSize::from_wh(w, h).expect("non-zero size"),
        )
        .expect("valid pixmap")
    }

    /// Render an arbitrary node tree onto a `width × height` canvas. The node is drawn
    /// with the renderer's `scale` applied.
    pub fn render_node(
        &self,
        node: &Node,
        width: u32,
        height: u32,
        background: dm_core::Color,
        fps: f64,
    ) -> Pixmap {
        let mut pm = Pixmap::new(width.max(1), height.max(1)).expect("non-zero size");
        pm.fill(convert::color(background));
        let s = self.options.scale as f32;
        let dc = raster::DrawCtx {
            fps,
            max_w: width,
            max_h: height,
        };
        self.draw_node(
            &dc,
            node,
            &mut pm,
            tiny_skia::Transform::from_scale(s, s),
            1.0,
        );
        pm
    }

    /// Lay out text (cached).
    pub fn layout_text(&self, text: &str, style: &TextStyle) -> Arc<TextLayout> {
        let key = layout_key(text, style);
        if let Some(l) = self.layouts.lock().get(&key) {
            return l.clone();
        }
        let l = Arc::new(text_layout::layout(&self.fonts, text, style));
        let mut map = self.layouts.lock();
        if map.len() > 4096 {
            map.clear();
        }
        map.insert(key, l.clone());
        l
    }

    /// Stop background decoder processes and drop cached video frames.
    pub fn release_media(&self) {
        self.videos.clear();
    }
}

fn layout_key(text: &str, s: &TextStyle) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    s.families.hash(&mut h);
    s.weight.hash(&mut h);
    s.italic.hash(&mut h);
    s.size.to_bits().hash(&mut h);
    s.align.hash(&mut h);
    s.line_height.to_bits().hash(&mut h);
    s.letter_spacing.to_bits().hash(&mut h);
    s.max_width.map(f64::to_bits).hash(&mut h);
    h.finish()
}

/// Convert a premultiplied pixmap to straight-alpha RGBA bytes.
pub fn to_straight_rgba(p: &Pixmap) -> Vec<u8> {
    let mut out = p.data().to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    out
}

/// Stop helper processes shared by all renderers (the browser behind HTML layers). Call
/// it once before the program exits.
pub fn shutdown() {
    #[cfg(feature = "html")]
    dm_html::shutdown();
}
