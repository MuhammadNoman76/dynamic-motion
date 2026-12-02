//! # dm-js
//!
//! Lets compositions be written in React and TypeScript while every pixel is still drawn by
//! the native renderer.
//!
//! The division of labour: a small Node.js worker bundles the project, evaluates the
//! React tree for a frame and prints the result as a scene description
//! ([`dm_scene::wire`]). This crate starts those workers, asks them for frames and turns
//! the answers into ordinary [`Composition`]s, so preview, export, motion blur and audio
//! work exactly as they do for compositions written in Rust. There is no browser in the
//! loop: evaluating a React tree takes well under a millisecond per frame.
//!
//! ```no_run
//! let bridge = dm_js::Bridge::start(dm_js::BridgeOptions::new("src/index.tsx")).unwrap();
//! for comp in bridge.compositions().unwrap() {
//!     println!("{} {}x{}", comp.id(), comp.meta.width, comp.meta.height);
//! }
//! ```
//!
//! ## Protocol
//!
//! Newline-delimited JSON over the worker's stdin and stdout. Requests carry an `id` that
//! the reply echoes:
//!
//! | request | reply |
//! |---------|-------|
//! | `{type: "compositions"}` | `{compositions: [{id, width, height, fps, durationInFrames, defaultProps, background}], fonts}` |
//! | `{type: "resolve", composition, props}` | `{meta: {width, height, fps, durationInFrames, props}}` |
//! | `{type: "bind", key, composition, props, meta}` | `{}` |
//! | `{type: "frame", key, frame}` | `{scene}` |
//!
//! Failures are `{ok: false, error}`. Workers also send the events `ready`, `reload`
//! (after a rebuild in watch mode), `buildError` and `fatal`.

mod worker;

use anyhow::{Context, Result, anyhow, bail};
use dm_core::Color;
use dm_scene::build::*;
use dm_scene::{Composition, FrameCtx, GoogleFont, Meta, Node, SceneFn, TextAlign};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use worker::Worker;

/// File extensions that are treated as JavaScript/TypeScript entry points.
pub const ENTRY_EXTENSIONS: &[&str] = &["tsx", "jsx", "ts", "js", "mts", "mjs"];

/// True if `path` looks like a React/TypeScript project entry.
pub fn is_entry(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ENTRY_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// How to start the JavaScript side.
#[derive(Clone, Debug)]
pub struct BridgeOptions {
    /// The file that calls `registerRoot`.
    pub entry: PathBuf,
    /// Rebuild when sources change and report it through [`Bridge::poll_reload`].
    pub watch: bool,
    /// Node.js processes evaluating frames; `0` picks a default.
    pub workers: usize,
    /// The SDK's worker script; found in `node_modules` when `None`.
    pub server: Option<PathBuf>,
}

impl BridgeOptions {
    pub fn new(entry: impl Into<PathBuf>) -> Self {
        BridgeOptions {
            entry: entry.into(),
            watch: false,
            workers: 0,
            server: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompInfo {
    id: String,
    width: f64,
    height: f64,
    fps: f64,
    duration_in_frames: f64,
    #[serde(default)]
    default_props: Value,
    #[serde(default)]
    background: Option<Color>,
}

#[derive(Deserialize, Default, Clone)]
struct Fonts {
    #[serde(default)]
    files: Vec<PathBuf>,
    #[serde(default)]
    google: Vec<GoogleFont>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetaInfo {
    width: f64,
    height: f64,
    fps: f64,
    duration_in_frames: f64,
    #[serde(default)]
    props: Value,
}

/// A message from a worker: the reply to a request or an event.
#[derive(Deserialize, Default)]
pub(crate) struct Reply {
    pub id: Option<u64>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub ok: Option<bool>,
    pub error: Option<String>,
    scene: Option<dm_scene::wire::WireNode>,
    compositions: Option<Vec<CompInfo>>,
    fonts: Option<Fonts>,
    meta: Option<MetaInfo>,
}

pub(crate) struct Shared {
    /// Bumped whenever a worker reports a successful rebuild.
    pub generation: AtomicU64,
    /// The most recent build error (watch mode).
    pub build_error: Mutex<Option<String>>,
    /// The first frame that failed since the last [`Bridge::take_error`].
    frame_error: Mutex<Option<String>>,
}

struct Inner {
    workers: Vec<Worker>,
    next: AtomicUsize,
    shared: Arc<Shared>,
    root: PathBuf,
    seen_generation: AtomicU64,
}

/// Running JavaScript workers for one project. Cheap to clone; the workers stop when the
/// last clone (and every composition created from it) is dropped.
#[derive(Clone)]
pub struct Bridge {
    inner: Arc<Inner>,
}

fn find_server(entry: &Path) -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("DMOTION_REACT_SERVER").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    let rel = Path::new("node_modules")
        .join("dynamic-motion")
        .join("dist")
        .join("server.js");
    let start = std::path::absolute(entry).unwrap_or_else(|_| entry.to_path_buf());
    for dir in start.ancestors().skip(1) {
        let candidate = dir.join(&rel);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    // A checkout of the repository: the SDK sits next to the build directory.
    if let Some(sdk) = sdk_dir() {
        return Ok(sdk.join("dist").join("server.js"));
    }
    bail!(
        "cannot find the React SDK. Install it in your project with\n\n    \
         npm install dynamic-motion react\n\n\
         (looked for {} from {} upwards)",
        rel.display(),
        start.parent().unwrap_or(Path::new(".")).display()
    )
}

/// The React SDK of the checkout this program was built from, if it is still there.
pub fn sdk_dir() -> Option<PathBuf> {
    let built = |sdk: &PathBuf| sdk.join("dist").join("server.js").is_file();
    // Next to the build directory: `target/release/dmotion` inside the checkout.
    let beside_exe = std::env::current_exe().ok().and_then(|exe| {
        exe.ancestors()
            .skip(1)
            .take(5)
            .map(|dir| dir.join("packages").join("react"))
            .find(built)
    });
    // Installed elsewhere (`cargo install --path`): the checkout it was compiled from.
    beside_exe.or_else(|| {
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("packages")
            .join("react");
        let sdk = std::path::absolute(&checkout).unwrap_or(checkout);
        built(&sdk).then_some(sdk)
    })
}

impl Bridge {
    /// Start the workers and wait until the project is bundled and loaded.
    pub fn start(opts: BridgeOptions) -> Result<Bridge> {
        let entry = std::path::absolute(&opts.entry).unwrap_or_else(|_| opts.entry.clone());
        if !entry.is_file() {
            bail!("no such file: {}", opts.entry.display());
        }
        let server = match &opts.server {
            Some(s) => s.clone(),
            None => find_server(&entry)?,
        };
        // Watch mode keeps a single worker so a rebuild is visible to every frame at once.
        let count = match (opts.watch, opts.workers) {
            (true, _) => 1,
            (false, 0) => 2,
            (false, n) => n.min(16),
        };
        let shared = Arc::new(Shared {
            generation: AtomicU64::new(0),
            build_error: Mutex::new(None),
            frame_error: Mutex::new(None),
        });
        let workers = (0..count)
            .map(|_| Worker::spawn(&server, &entry, opts.watch, shared.clone()))
            .collect::<Result<Vec<_>>>()?;
        for w in &workers {
            w.wait_ready()?;
        }
        let root = entry
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Ok(Bridge {
            inner: Arc::new(Inner {
                workers,
                next: AtomicUsize::new(0),
                shared,
                root,
                seen_generation: AtomicU64::new(0),
            }),
        })
    }

    /// Directory of the entry file; relative asset paths resolve against it.
    pub fn asset_root(&self) -> &Path {
        &self.inner.root
    }

    /// The compositions the project registers.
    pub fn compositions(&self) -> Result<Vec<Composition>> {
        let reply = self.inner.workers[0].request(json!({ "type": "compositions" }))?;
        let fonts = reply.fonts.unwrap_or_default();
        let infos = reply
            .compositions
            .context("the worker did not list any compositions")?;
        if infos.is_empty() {
            bail!(
                "the project registers no compositions; render <Composition> elements from \
                 the component passed to registerRoot()"
            );
        }
        Ok(infos
            .into_iter()
            .map(|info| self.composition(info, &fonts))
            .collect())
    }

    fn composition(&self, info: CompInfo, fonts: &Fonts) -> Composition {
        let meta = Meta {
            id: info.id.clone(),
            width: dim(info.width),
            height: dim(info.height),
            fps: info.fps,
            duration: dim(info.duration_in_frames),
            background: info.background.unwrap_or(Color::BLACK),
        };
        let inner = self.inner.clone();
        let id = info.id;
        let mut comp = Composition::from_factory(meta, info.default_props, move |props, meta| {
            // `calculateMetadata` runs on the JavaScript side.
            let reply = inner.workers[0].request(json!({
                "type": "resolve", "composition": id, "props": props,
            }))?;
            let m = reply.meta.context("the worker did not return metadata")?;
            meta.width = dim(m.width);
            meta.height = dim(m.height);
            meta.fps = m.fps;
            meta.duration = dim(m.duration_in_frames);
            let binding = Arc::new(Binding::new(&id, &m));
            let inner = inner.clone();
            Ok(Arc::new(move |ctx: &FrameCtx| inner.frame(&binding, ctx)) as SceneFn)
        });
        comp.fonts = fonts.files.clone();
        comp.google_fonts = fonts.google.clone();
        comp
    }

    /// In watch mode: `Some` when the project was rebuilt since the last call, with the
    /// new compositions or the build error.
    pub fn poll_reload(&self) -> Option<Result<Vec<Composition>>> {
        if let Some(e) = self.inner.shared.build_error.lock().take() {
            return Some(Err(anyhow!(e)));
        }
        let now = self.inner.shared.generation.load(Ordering::SeqCst);
        if self.inner.seen_generation.swap(now, Ordering::SeqCst) == now {
            return None;
        }
        for w in &self.inner.workers {
            w.forget_bindings();
        }
        Some(self.compositions())
    }

    /// The first error raised while evaluating a frame since the last call. Frames that
    /// fail draw the error message instead of the scene, so exports check this.
    pub fn take_error(&self) -> Option<String> {
        self.inner.shared.frame_error.lock().take()
    }
}

fn dim(v: f64) -> u32 {
    if v.is_finite() {
        v.round().clamp(0.0, u32::MAX as f64) as u32
    } else {
        0
    }
}

/// A composition bound to concrete props, identified by a key the workers remember.
pub(crate) struct Binding {
    pub key: String,
    pub request: String,
}

impl Binding {
    fn new(composition: &str, meta: &MetaInfo) -> Binding {
        use std::hash::{Hash, Hasher};
        let size = json!({
            "width": meta.width,
            "height": meta.height,
            "fps": meta.fps,
            "durationInFrames": meta.duration_in_frames,
        });
        let mut h = std::collections::hash_map::DefaultHasher::new();
        composition.hash(&mut h);
        meta.props.to_string().hash(&mut h);
        size.to_string().hash(&mut h);
        let key = format!("{:016x}", h.finish());
        // The bind request minus its id, ready to be sent to any worker.
        let request = json!({
            "type": "bind", "key": key, "composition": composition, "props": meta.props,
            "meta": size,
        })
        .to_string();
        Binding { key, request }
    }
}

impl Inner {
    fn frame(&self, binding: &Binding, ctx: &FrameCtx) -> Node {
        match self.try_frame(binding, ctx.frame) {
            Ok(node) => node,
            Err(e) => {
                let message = format!("{e:#}");
                let mut slot = self.shared.frame_error.lock();
                if slot.is_none() {
                    eprintln!("error: frame {}: {message}", ctx.frame);
                    *slot = Some(format!("frame {}: {message}", ctx.frame));
                }
                error_card(ctx, &message)
            }
        }
    }

    fn try_frame(&self, binding: &Binding, frame: f64) -> Result<Node> {
        let n = self.workers.len();
        let first = self.next.fetch_add(1, Ordering::Relaxed);
        let worker = (0..n)
            .map(|i| &self.workers[(first + i) % n])
            .find(|w| w.is_alive())
            .ok_or_else(|| anyhow!("the JavaScript worker exited"))?;
        worker.ensure_bound(binding)?;
        let reply = worker.request(json!({
            "type": "frame", "key": binding.key, "frame": frame,
        }))?;
        let scene = reply.scene.context("the worker returned no scene")?;
        scene.into_node().map_err(|e| anyhow!(e))
    }
}

/// What a frame shows when its component threw: the message, readable in the preview.
fn error_card(ctx: &FrameCtx, message: &str) -> Node {
    let size = (ctx.height / 30.0).clamp(14.0, 40.0);
    let lines: Vec<&str> = message.lines().take(12).collect();
    group([
        rect(ctx.width, ctx.height)
            .fill(Color::hex("#2a0a0f"))
            .pos(ctx.center()),
        text("Error")
            .font_size(size * 1.6)
            .weight(700)
            .fill(Color::hex("#fca5a5"))
            .align(TextAlign::Left)
            .at(ctx.width * 0.06, ctx.height * 0.12),
        text(lines.join("\n"))
            .font("monospace")
            .font_size(size)
            .fill(Color::hex("#fee2e2"))
            .align(TextAlign::Left)
            .max_width(ctx.width * 0.88)
            .anchor(0.0, 0.0)
            .at(ctx.width * 0.06, ctx.height * 0.2),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries() {
        assert!(is_entry(Path::new("src/index.tsx")));
        assert!(is_entry(Path::new("video.JSX")));
        assert!(is_entry(Path::new("a/b.mjs")));
        assert!(!is_entry(Path::new("intro.json")));
        assert!(!is_entry(Path::new("Cargo.toml")));
    }

    #[test]
    fn bindings_are_stable_and_distinct() {
        let meta = |title: &str| MetaInfo {
            width: 1920.0,
            height: 1080.0,
            fps: 30.0,
            duration_in_frames: 90.0,
            props: json!({ "title": title }),
        };
        let a = Binding::new("Main", &meta("Hi"));
        let b = Binding::new("Main", &meta("Hi"));
        let c = Binding::new("Main", &meta("Yo"));
        let d = Binding::new("Other", &meta("Hi"));
        assert_eq!(a.key, b.key);
        assert_ne!(a.key, c.key);
        assert_ne!(a.key, d.key);
        let req: Value = serde_json::from_str(&a.request).unwrap();
        assert_eq!(req["type"], "bind");
        assert_eq!(req["props"]["title"], "Hi");
        assert_eq!(req["meta"]["durationInFrames"], 90.0);
    }

    #[test]
    fn replies_parse() {
        let r: Reply = serde_json::from_str(
            r##"{"id": 3, "ok": true, "scene": {"type": "rect", "width": 4, "height": 2, "fill": "#ff0000"}}"##,
        )
        .unwrap();
        assert_eq!(r.id, Some(3));
        assert!(!r.scene.unwrap().into_node().unwrap().is_empty());
        let r: Reply = serde_json::from_str(r#"{"type": "reload"}"#).unwrap();
        assert_eq!((r.id, r.kind.as_deref()), (None, Some("reload")));
        let r: Reply = serde_json::from_str(
            r##"{"id": 1, "ok": true, "compositions": [{"id": "A", "width": 1920, "height": 1080,
                "fps": 30, "durationInFrames": 90, "defaultProps": {"x": 1}, "background": "#102030"}],
                "fonts": {"files": ["a.ttf"], "google": ["Inter:400,700"]}}"##,
        )
        .unwrap();
        let c = &r.compositions.unwrap()[0];
        assert_eq!((c.id.as_str(), dim(c.duration_in_frames)), ("A", 90));
        assert_eq!(r.fonts.unwrap().google[0].weights, [400, 700]);
    }

    #[test]
    fn error_cards_show_the_message() {
        let ctx = FrameCtx::new(0.0, 30.0, 1280.0, 720.0, 30.0);
        assert_eq!(error_card(&ctx, "boom\nat line 3").children().len(), 3);
    }

    #[test]
    fn missing_entry_is_reported() {
        let err = Bridge::start(BridgeOptions::new("definitely/not/here.tsx"))
            .err()
            .expect("must fail");
        assert!(err.to_string().contains("no such file"));
    }
}
