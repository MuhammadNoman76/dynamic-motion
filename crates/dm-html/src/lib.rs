//! # dm-html
//!
//! HTML layers: web content rendered by a headless browser (Chrome, Chromium or Edge,
//! whichever is installed) and handed back as pixels with an alpha channel.
//!
//! Unlike a screen recording, the page runs on a virtual clock. Before every capture the
//! clock is set to the frame being rendered and CSS animations, transitions, the Web
//! Animations API, `requestAnimationFrame`, `performance.now()` and `Date` all follow it.
//! Ordinary web animations therefore render frame-accurately and identically on every
//! run, and frames can be captured in any order.
//!
//! One browser is shared by the whole process and started on first use; tabs are pooled
//! so parallel render threads capture at the same time.

mod browser;
mod ws;

pub use browser::find_browser;

use anyhow::{Context, Result, bail};
use browser::{Browser, Page};
use parking_lot::{Condvar, Mutex};
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

const RUNTIME: &str = include_str!("runtime.js");

/// What to capture.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// Markup: a body fragment or a complete document.
    pub markup: Option<&'a str>,
    /// A URL or local file to load instead of `markup`.
    pub url: Option<&'a str>,
    pub css: Option<&'a str>,
    pub head: Option<&'a str>,
    /// Directory that relative URLs in the markup resolve against.
    pub base_dir: Option<&'a Path>,
    /// Viewport in CSS pixels.
    pub width: u32,
    pub height: u32,
    /// Device pixels per CSS pixel.
    pub scale: f64,
    pub frame: f64,
    pub fps: f64,
    /// Length of the page's timeline in frames.
    pub duration: f64,
    /// JSON for `window.dmotion.props`.
    pub props: Option<&'a str>,
}

/// A captured frame.
pub struct Capture {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha RGBA.
    pub rgba: Vec<u8>,
    /// Whether the page looks like it changes over time (running animations, scripts,
    /// canvases, frame listeners). Static pages only need to be captured once.
    pub animated: bool,
}

/// A sound a page declares for one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// A path, `file:` URL or `http(s)` URL.
    pub src: String,
    /// Position in the source in seconds.
    pub time: f64,
    pub volume: f64,
    pub playback_rate: f64,
}

/// True if a browser for HTML layers is installed.
pub fn available() -> bool {
    find_browser().is_some()
}

struct Tab {
    page: Page,
    /// Identity of the loaded document (everything except a swappable body).
    doc: Option<u64>,
    /// Hash of the body currently in the document.
    body: Option<u64>,
    viewport: (u32, u32, u64),
}

struct Pool {
    browser: Browser,
    idle: Vec<Tab>,
    /// Tabs handed out plus tabs idle.
    total: usize,
    docs: PathBuf,
}

static POOL: Mutex<Option<Pool>> = Mutex::new(None);
static FREED: Condvar = Condvar::new();

fn max_tabs() -> usize {
    std::env::var("DMOTION_HTML_TABS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .min(6)
        })
        .max(1)
}

/// Stop the shared browser, if one is running. Call this before the process exits;
/// the browser is also stopped when the process dies on Windows and Linux.
pub fn shutdown() {
    let pool = POOL.lock().take();
    if let Some(pool) = pool {
        let docs = pool.docs.clone();
        drop(pool);
        let _ = std::fs::remove_dir_all(docs);
    }
    FREED.notify_all();
}

fn hash_of(parts: &[&dyn DynHash]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts {
        p.dyn_hash(&mut h);
    }
    h.finish()
}

trait DynHash {
    fn dyn_hash(&self, h: &mut dyn Hasher);
}

impl<T: Hash> DynHash for T {
    fn dyn_hash(&self, mut h: &mut dyn Hasher) {
        self.hash(&mut h);
    }
}

/// Take a tab out of the pool, preferring one that already shows document `doc`.
fn checkout(doc: u64) -> Result<Tab> {
    let mut guard = POOL.lock();
    loop {
        if guard.is_none() {
            let browser = Browser::launch()?;
            let docs = std::env::temp_dir().join(format!("dmotion-html-{}", std::process::id()));
            std::fs::create_dir_all(&docs)?;
            *guard = Some(Pool {
                browser,
                idle: Vec::new(),
                total: 0,
                docs,
            });
        }
        let pool = guard.as_mut().expect("pool was just created");
        if let Some(i) = pool.idle.iter().position(|t| t.doc == Some(doc)) {
            return Ok(pool.idle.swap_remove(i));
        }
        if pool.total < max_tabs() {
            pool.total += 1;
            let created = pool.browser.new_page().and_then(|mut page| {
                page.call("Page.enable", json!({}))?;
                page.call(
                    "Page.addScriptToEvaluateOnNewDocument",
                    json!({ "source": RUNTIME }),
                )?;
                Ok(page)
            });
            return match created {
                Ok(page) => Ok(Tab {
                    page,
                    doc: None,
                    body: None,
                    viewport: (0, 0, 0),
                }),
                Err(e) => {
                    pool.total -= 1;
                    Err(e)
                }
            };
        }
        if let Some(tab) = pool.idle.pop() {
            return Ok(tab);
        }
        FREED.wait(&mut guard);
    }
}

fn checkin(tab: Option<Tab>) {
    let mut guard = POOL.lock();
    if let Some(pool) = guard.as_mut() {
        match tab {
            Some(t) => pool.idle.push(t),
            // A tab that failed is abandoned so a broken page cannot poison later frames.
            None => pool.total = pool.total.saturating_sub(1),
        }
    }
    drop(guard);
    FREED.notify_one();
}

fn file_url(path: &Path) -> String {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut s = abs.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = s.strip_prefix("//?/") {
        s = stripped.to_string();
    }
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            '%' => out.push_str("%25"),
            c => out.push(c),
        }
    }
    out
}

fn is_remote(url: &str) -> bool {
    let l = url.trim_start().to_ascii_lowercase();
    l.starts_with("http://")
        || l.starts_with("https://")
        || l.starts_with("file://")
        || l.starts_with("data:")
}

/// Markup that has to be part of the document itself (scripts only run when parsed with
/// the page) instead of being swapped into a kept-alive document.
fn needs_own_document(markup: &str) -> bool {
    let head = markup.trim_start();
    let lower: String = head
        .chars()
        .take(16)
        .collect::<String>()
        .to_ascii_lowercase();
    lower.starts_with("<!doctype") || lower.starts_with("<html") || contains_ci(markup, "<script")
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    let n = needle.as_bytes();
    haystack
        .as_bytes()
        .windows(n.len())
        .any(|w| w.eq_ignore_ascii_case(n))
}

const RESET: &str = "html,body{margin:0;padding:0;width:100%;height:100%;overflow:hidden;\
background:transparent}#dmotion-root{position:relative;width:100%;height:100%}";

/// The document a request needs, as a URL to navigate to, plus the markup to swap into its
/// body afterwards (when the document is a reusable shell).
fn document<'a>(req: &Request<'a>, docs: &Path, doc_key: u64) -> Result<(String, Option<&'a str>)> {
    if let Some(url) = req.url {
        let target = if is_remote(url) {
            url.to_string()
        } else {
            let p = Path::new(url);
            let p = match req.base_dir {
                Some(base) if p.is_relative() => base.join(p),
                _ => p.to_path_buf(),
            };
            if !p.is_file() {
                bail!("HTML file not found: {}", p.display());
            }
            file_url(&p)
        };
        return Ok((target, None));
    }
    let markup = req.markup.context("an HTML layer needs markup or a URL")?;
    let own = needs_own_document(markup);
    let full = {
        let t = markup.trim_start();
        let lower: String = t.chars().take(16).collect::<String>().to_ascii_lowercase();
        lower.starts_with("<!doctype") || lower.starts_with("<html")
    };
    let base = req
        .base_dir
        .map(|d| format!("<base href=\"{}/\">", file_url(d)))
        .unwrap_or_default();
    let extra_css = req.css.unwrap_or_default();
    let html = if full {
        // A complete document: only add the base URL and the extra CSS.
        let inject = format!("{base}<style>{extra_css}</style>");
        match markup.to_ascii_lowercase().find("<head>") {
            Some(i) => format!("{}{inject}{}", &markup[..i + 6], &markup[i + 6..]),
            None => format!("{inject}{markup}"),
        }
    } else {
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\">{base}<style>{RESET}</style>\
             {}<style>{extra_css}</style></head><body><div id=\"dmotion-root\">{}</div></body></html>",
            req.head.unwrap_or_default(),
            if own { markup } else { "" },
        )
    };
    let file = docs.join(format!("{doc_key:016x}.html"));
    if !file.is_file() {
        // Write then rename so a tab never loads a half-written document.
        let tmp = docs.join(format!(
            "{doc_key:016x}.{:?}.tmp",
            std::thread::current().id()
        ));
        std::fs::write(&tmp, html)?;
        if std::fs::rename(&tmp, &file).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    Ok((file_url(&file), (!own).then_some(markup)))
}

fn load(tab: &mut Tab, url: &str) -> Result<()> {
    tab.page.call("Page.navigate", json!({ "url": url }))?;
    // Wait for the new document (not the one being replaced) to finish loading.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let ready = tab.page.eval(
            "location.href !== 'about:blank' && document.readyState === 'complete' && !!window.__dmotion",
        );
        match ready {
            Ok(Value::Bool(true)) => break,
            // While the navigation commits there is briefly no script context.
            Ok(_) | Err(_) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            Ok(_) => bail!("timed out loading {url}"),
            Err(e) => return Err(e).with_context(|| format!("cannot load {url}")),
        }
    }
    tab.page.call(
        "Emulation.setDefaultBackgroundColorOverride",
        json!({ "color": { "r": 0, "g": 0, "b": 0, "a": 0 } }),
    )?;
    Ok(())
}

/// Bring a tab to the requested page and frame. Returns what the page reported:
/// whether it animates and which sounds it declares. `present` waits until the new
/// frame is on screen, which a screenshot needs and a question about sounds does not.
fn seek_on(
    tab: &mut Tab,
    req: &Request,
    docs: &Path,
    doc_key: u64,
    present: bool,
) -> Result<Value> {
    let (w, h) = (req.width.clamp(1, 16_384), req.height.clamp(1, 16_384));
    let scale = if req.scale.is_finite() {
        req.scale.clamp(0.1, 8.0)
    } else {
        1.0
    };
    let viewport = (w, h, scale.to_bits());
    if tab.viewport != viewport {
        tab.page.call(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": w, "height": h, "deviceScaleFactor": scale, "mobile": false }),
        )?;
        tab.viewport = viewport;
    }

    let (url, body) = document(req, docs, doc_key)?;
    if tab.doc != Some(doc_key) {
        tab.doc = None;
        tab.body = None;
        load(tab, &url)?;
        tab.doc = Some(doc_key);
    }
    if let Some(markup) = body {
        let key = hash_of(&[&markup]);
        if tab.body != Some(key) {
            tab.page
                .eval(&format!("__dmotion.setBody({})", Value::from(markup)))?;
            tab.body = Some(key);
        }
    }

    let props: Value = req
        .props
        .and_then(|p| serde_json::from_str(p).ok())
        .unwrap_or_else(|| json!({}));
    let fps = if req.fps > 0.0 { req.fps } else { 30.0 };
    let state = json!({
        "frame": req.frame,
        "fps": fps,
        "time": req.frame / fps,
        "durationInFrames": req.duration,
        "width": w,
        "height": h,
        "props": props,
        "present": present,
    });
    let seek = tab.page.eval(&format!("__dmotion.seek({state})"))?;
    if let Some(problem) = seek["fatal"].as_str() {
        bail!("{problem}");
    }
    if let Some(errors) = seek["errors"].as_array() {
        for e in errors.iter().filter_map(Value::as_str) {
            eprintln!("warning: HTML layer script error: {e}");
        }
    }

    Ok(seek)
}

fn capture_on(tab: &mut Tab, req: &Request, docs: &Path, doc_key: u64) -> Result<Capture> {
    let seek = seek_on(tab, req, docs, doc_key, true)?;
    let shot = tab.page.call(
        "Page.captureScreenshot",
        json!({ "format": "png", "optimizeForSpeed": true, "captureBeyondViewport": false }),
    )?;
    let data = shot["data"]
        .as_str()
        .context("the browser returned no screenshot")?;
    let png = ws::base64_decode(data.as_bytes())?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .context("cannot decode the browser screenshot")?
        .into_rgba8();
    let (width, height) = img.dimensions();
    Ok(Capture {
        width,
        height,
        rgba: img.into_raw(),
        animated: seek["animated"].as_bool().unwrap_or(true),
    })
}

/// Everything that makes a document different; a swappable body is not part of it.
fn document_key(req: &Request) -> u64 {
    let own = req.markup.is_some_and(needs_own_document);
    hash_of(&[
        &req.url,
        &req.css,
        &req.head,
        &req.base_dir,
        &own.then_some(req.markup),
    ])
}

fn with_tab<T>(req: &Request, run: impl FnOnce(&mut Tab, &Path, u64) -> Result<T>) -> Result<T> {
    let doc_key = document_key(req);
    let mut tab = checkout(doc_key)?;
    let docs = match POOL.lock().as_ref() {
        Some(p) => p.docs.clone(),
        None => bail!("the browser was shut down"),
    };
    let result = run(&mut tab, &docs, doc_key);
    checkin(result.is_ok().then_some(tab));
    result
}

/// Render a page at a frame of its timeline.
pub fn capture(req: &Request) -> Result<Capture> {
    with_tab(req, |tab, docs, key| capture_on(tab, req, docs, key))
}

/// The sounds a page declares at a frame of its timeline, without taking a picture.
/// Pages declare them by setting `window.dmotion.sounds` while handling the frame.
pub fn sounds(req: &Request) -> Result<Vec<Sound>> {
    let seek = with_tab(req, |tab, docs, key| seek_on(tab, req, docs, key, false))?;
    let list = seek["sounds"].as_array().cloned().unwrap_or_default();
    Ok(list
        .iter()
        .filter_map(|s| {
            Some(Sound {
                src: s["src"].as_str().filter(|v| !v.is_empty())?.to_string(),
                time: s["time"].as_f64()?,
                volume: s["volume"].as_f64().unwrap_or(1.0),
                playback_rate: s["playbackRate"].as_f64().unwrap_or(1.0),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls() {
        if cfg!(windows) {
            assert_eq!(
                file_url(Path::new(r"C:\a b\c#d.html")),
                "file:///C:/a%20b/c%23d.html"
            );
        } else {
            assert_eq!(file_url(Path::new("/a b/c.html")), "file:///a%20b/c.html");
        }
    }

    #[test]
    fn document_kinds() {
        assert!(needs_own_document("<!DOCTYPE html><html></html>"));
        assert!(needs_own_document("  <html><body></body></html>"));
        assert!(needs_own_document("<div></div><SCRIPT>1</SCRIPT>"));
        assert!(!needs_own_document("<div class=\"card\">description</div>"));
        assert!(is_remote("https://example.com"));
        assert!(!is_remote("pages/card.html"));
    }

    #[test]
    fn hashes_distinguish_documents() {
        let a = hash_of(&[&Some("a"), &None::<&str>]);
        let b = hash_of(&[&None::<&str>, &Some("a")]);
        assert_ne!(a, b);
        assert_eq!(a, hash_of(&[&Some("a"), &None::<&str>]));
    }
}
