//! # dm-assets
//!
//! Where assets come from. Local paths are resolved against an asset root; `http(s)://`
//! sources are downloaded once into an on-disk cache; Google Fonts are fetched by family
//! name. Everything is keyed by URL, so repeated renders work offline.
//!
//! The cache lives in the platform cache directory (`%LOCALAPPDATA%\dynamic-motion`,
//! `~/Library/Caches/dynamic-motion`, `$XDG_CACHE_HOME/dynamic-motion`) and can be moved
//! with `DMOTION_CACHE_DIR`.

use anyhow::{Context, Result, bail};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The FFmpeg executable (`DMOTION_FFMPEG` overrides the `ffmpeg` found on `PATH`).
pub fn ffmpeg_bin() -> String {
    std::env::var("DMOTION_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

/// The ffprobe executable (`DMOTION_FFPROBE` overrides the `ffprobe` found on `PATH`).
pub fn ffprobe_bin() -> String {
    std::env::var("DMOTION_FFPROBE").unwrap_or_else(|_| "ffprobe".into())
}

/// True for `http://` and `https://` sources.
pub fn is_url(s: &str) -> bool {
    let l = s.trim_start().as_bytes();
    l.len() > 8
        && (l[..7].eq_ignore_ascii_case(b"http://") || l[..8].eq_ignore_ascii_case(b"https://"))
}

/// True if a path actually holds a URL (asset sources are passed around as paths).
pub fn path_is_url(p: &Path) -> bool {
    p.to_str().is_some_and(is_url)
}

/// Directory holding downloaded assets.
pub fn cache_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("DMOTION_CACHE_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("Caches"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    };
    base.unwrap_or_else(std::env::temp_dir)
        .join("dynamic-motion")
}

/// Resolve an asset source to a local file: URLs are downloaded (and cached), relative
/// paths are joined onto `root`.
pub fn locate(src: &Path, root: Option<&Path>) -> Result<PathBuf> {
    if let Some(s) = src.to_str().filter(|s| is_url(s)) {
        return fetch(s);
    }
    if let Some(local) = src.to_str().and_then(file_url_path) {
        return Ok(local);
    }
    Ok(match root {
        Some(r) if src.is_relative() => r.join(src),
        _ => src.to_path_buf(),
    })
}

/// The local path of a `file:` URL (as browsers write them), or `None` for anything else.
pub fn file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url.trim().strip_prefix("file://")?;
    // file:///C:/dir/a%20b.mp4 on Windows, file:///home/a.mp4 elsewhere.
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(hi), Some(lo)) => {
                    decoded.push((hi * 16 + lo) as u8);
                    i += 3;
                    continue;
                }
                _ => decoded.push(b'%'),
            },
            b => decoded.push(b),
        }
        i += 1;
    }
    let mut path = String::from_utf8(decoded).ok()?;
    // "/C:/dir" -> "C:/dir"
    let drive = path.as_bytes();
    if drive.len() > 2 && drive[0] == b'/' && drive[2] == b':' && drive[1].is_ascii_alphabetic() {
        path.remove(0);
    }
    Some(PathBuf::from(path))
}

/// 64-bit FNV-1a, stable across runs and platforms (cache file names depend on it).
pub fn stable_hash(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// File extension of a URL's path component, lowercased, if it looks like one.
fn url_extension(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next()?;
    let (_, ext) = name.rsplit_once('.')?;
    ((1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| ext.to_ascii_lowercase())
}

fn cache_path(url: &str) -> PathBuf {
    let mut name = format!("{:016x}", stable_hash(url.as_bytes()));
    if let Some(ext) = url_extension(url) {
        name.push('.');
        name.push_str(&ext);
    }
    cache_dir().join("assets").join(name)
}

/// One lock per URL so parallel render threads download a file only once.
fn url_lock(url: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    LOCKS
        .get_or_init(Default::default)
        .lock()
        .entry(url.to_string())
        .or_default()
        .clone()
}

/// Download `url` into the cache (unless it is already there) and return the local path.
pub fn fetch(url: &str) -> Result<PathBuf> {
    let url = url.trim();
    let dest = cache_path(url);
    if dest.is_file() {
        return Ok(dest);
    }
    let lock = url_lock(url);
    let _guard = lock.lock();
    if dest.is_file() {
        return Ok(dest);
    }
    let dir = dest.parent().expect("cache path has a parent");
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let part = dest.with_extension(format!("part{}", std::process::id()));
    let result = download(url, &part).and_then(|()| {
        std::fs::rename(&part, &dest).with_context(|| format!("cannot write {}", dest.display()))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.with_context(|| format!("cannot download {url}"))?;
    Ok(dest)
}

#[cfg(feature = "remote")]
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(300)))
            .user_agent(concat!("dynamic-motion/", env!("CARGO_PKG_VERSION")))
            .build()
            .into()
    })
}

#[cfg(feature = "remote")]
fn download(url: &str, to: &Path) -> Result<()> {
    let mut resp = agent().get(url).call()?;
    let mut file = std::fs::File::create(to)?;
    std::io::copy(&mut resp.body_mut().as_reader(), &mut file)?;
    Ok(())
}

#[cfg(not(feature = "remote"))]
fn download(_url: &str, _to: &Path) -> Result<()> {
    bail!("this build cannot download remote assets (enable the `remote` feature)")
}

#[cfg(feature = "remote")]
fn get_text(url: &str) -> Result<String> {
    let mut resp = agent().get(url).call()?;
    Ok(resp.body_mut().read_to_string()?)
}

#[cfg(not(feature = "remote"))]
fn get_text(_url: &str) -> Result<String> {
    bail!("this build cannot download remote assets (enable the `remote` feature)")
}

/// Download a small text resource (an API reply, a stylesheet). Not cached.
pub fn fetch_text(url: &str) -> Result<String> {
    get_text(url).with_context(|| format!("cannot load {url}"))
}

/// The Google Fonts stylesheet URL for a family.
fn google_css_url(family: &str, weights: &[u16], italic: bool) -> String {
    let mut w: Vec<u16> = weights.iter().map(|w| (*w).clamp(1, 1000)).collect();
    if w.is_empty() {
        w.push(400);
    }
    w.sort_unstable();
    w.dedup();
    let fam = family.trim().replace(' ', "+");
    let axes = if italic {
        let both: Vec<String> = [0, 1]
            .iter()
            .flat_map(|i| w.iter().map(move |x| format!("{i},{x}")))
            .collect();
        format!("ital,wght@{}", both.join(";"))
    } else {
        let list: Vec<String> = w.iter().map(u16::to_string).collect();
        format!("wght@{}", list.join(";"))
    };
    format!("https://fonts.googleapis.com/css2?family={fam}:{axes}&display=swap")
}

/// Font file URLs referenced by a stylesheet.
fn css_font_urls(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = css;
    while let Some(i) = rest.find("url(") {
        rest = &rest[i + 4..];
        let Some(end) = rest.find(')') else { break };
        let u = rest[..end].trim().trim_matches(['"', '\'']);
        if is_url(u) && !out.iter().any(|o| o == u) {
            out.push(u.to_string());
        }
        rest = &rest[end..];
    }
    out
}

/// Download a Google Fonts family in the given weights (and their italics when `italic`)
/// and return the font files. Results are cached, so this needs the network only once.
///
/// ```no_run
/// let files = dm_assets::google_font("Inter", &[400, 700], false).unwrap();
/// assert_eq!(files.len(), 2);
/// ```
pub fn google_font(family: &str, weights: &[u16], italic: bool) -> Result<Vec<PathBuf>> {
    if family.trim().is_empty() {
        bail!("empty Google Fonts family name");
    }
    let css_url = google_css_url(family, weights, italic);
    let css_cache = cache_dir()
        .join("google-fonts")
        .join(format!("{:016x}.css", stable_hash(css_url.as_bytes())));
    let css = match std::fs::read_to_string(&css_cache) {
        Ok(c) if !c.trim().is_empty() => c,
        _ => {
            let lock = url_lock(&css_url);
            let _guard = lock.lock();
            // Google serves static TrueType files to clients it does not recognise, which
            // is exactly what the text shaper wants.
            let css = get_text(&css_url).with_context(|| {
                format!("cannot load Google Font {family:?} (is the family name right?)")
            })?;
            if let Some(dir) = css_cache.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let _ = std::fs::write(&css_cache, &css);
            css
        }
    };
    let urls = css_font_urls(&css);
    if urls.is_empty() {
        bail!("Google Fonts returned no font files for {family:?}");
    }
    urls.iter().map(|u| fetch(u)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert!(is_url("https://example.com/a.png"));
        assert!(is_url("HTTP://example.com/a.png"));
        assert!(!is_url("assets/a.png"));
        assert!(!is_url("C:/a.png"));
        assert!(!is_url("héllo wörld.png"));
        assert!(path_is_url(Path::new("https://example.com/a.png")));
    }

    #[test]
    fn extensions() {
        assert_eq!(
            url_extension("https://x.y/a/b.PNG?v=1").as_deref(),
            Some("png")
        );
        assert_eq!(url_extension("https://x.y/a/b"), None);
        assert_eq!(url_extension("https://x.y/a.b/c"), None);
        assert!(
            cache_path("https://x.y/v.mp4")
                .to_string_lossy()
                .ends_with(".mp4")
        );
    }

    #[test]
    fn file_urls_become_paths() {
        assert_eq!(
            file_url_path("file:///C:/My%20Videos/clip.mp4"),
            Some(PathBuf::from("C:/My Videos/clip.mp4"))
        );
        assert_eq!(
            file_url_path("file:///home/me/a%23b.wav"),
            Some(PathBuf::from("/home/me/a#b.wav"))
        );
        assert_eq!(
            file_url_path("file:///tmp/100%.txt"),
            Some(PathBuf::from("/tmp/100%.txt"))
        );
        assert_eq!(file_url_path("https://example.com/a.mp4"), None);
        assert_eq!(file_url_path("clip.mp4"), None);
        let p = locate(Path::new("file:///C:/a/b.png"), Some(Path::new("root"))).unwrap();
        assert_eq!(p, PathBuf::from("C:/a/b.png"));
    }

    #[test]
    fn locate_local() {
        let p = locate(Path::new("a/b.png"), Some(Path::new("root"))).unwrap();
        assert_eq!(p, Path::new("root").join("a/b.png"));
        let abs = std::env::temp_dir().join("x.png");
        assert_eq!(locate(&abs, Some(Path::new("root"))).unwrap(), abs);
    }

    #[test]
    fn google_urls() {
        assert_eq!(
            google_css_url("Playfair Display", &[700, 400, 700], false),
            "https://fonts.googleapis.com/css2?family=Playfair+Display:wght@400;700&display=swap"
        );
        assert_eq!(
            google_css_url("Inter", &[], true),
            "https://fonts.googleapis.com/css2?family=Inter:ital,wght@0,400;1,400&display=swap"
        );
    }

    #[test]
    fn css_parsing() {
        let css = "@font-face { src: url(https://fonts.gstatic.com/s/a.ttf) format('truetype'); }\n\
                   @font-face { src: url('https://fonts.gstatic.com/s/b.ttf'); }\n\
                   @font-face { src: url(https://fonts.gstatic.com/s/a.ttf); }";
        assert_eq!(
            css_font_urls(css),
            vec![
                "https://fonts.gstatic.com/s/a.ttf".to_string(),
                "https://fonts.gstatic.com/s/b.ttf".to_string()
            ]
        );
    }

    #[test]
    fn hash_is_stable() {
        assert_eq!(stable_hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(stable_hash(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
