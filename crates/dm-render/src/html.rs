//! HTML layers: captured by the browser, cached here.

use crate::images::pixmap_from_rgba;
use dm_scene::{HtmlNode, HtmlSource};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use tiny_skia as sk;

/// Frame slot used for pages that look the same on every frame.
const STILL: u64 = u64::MAX;

/// Memory spent on captured pages before the least recently used ones are dropped.
const BUDGET_BYTES: usize = 512 * 1024 * 1024;

#[derive(Default)]
struct Pictures {
    map: HashMap<(u64, u64), (Arc<sk::Pixmap>, u64)>,
    bytes: usize,
    tick: u64,
}

impl Pictures {
    fn get(&mut self, key: (u64, u64)) -> Option<Arc<sk::Pixmap>> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(&key).map(|(p, used)| {
            *used = tick;
            p.clone()
        })
    }

    fn insert(&mut self, key: (u64, u64), p: Arc<sk::Pixmap>) {
        self.tick += 1;
        self.bytes += p.data().len();
        if let Some((old, _)) = self.map.insert(key, (p, self.tick)) {
            self.bytes -= old.data().len();
        }
        while self.bytes > BUDGET_BYTES && self.map.len() > 1 {
            let Some(oldest) = self.map.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| *k) else {
                break;
            };
            if let Some((p, _)) = self.map.remove(&oldest) {
                self.bytes -= p.data().len();
            }
        }
    }
}

/// Captured pages. A page that does not animate is captured once and reused for every
/// frame, so static HTML costs nothing after the first frame.
#[derive(Default)]
pub(crate) struct HtmlCache {
    pictures: Mutex<Pictures>,
    /// Whether each document turned out to change over time.
    animated: Mutex<HashMap<u64, bool>>,
    /// One gate per document so parallel threads do not all make the first capture.
    gates: Mutex<HashMap<u64, Arc<Mutex<()>>>>,
}

fn document_key(node: &HtmlNode, scale: f64, root: Option<&Path>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    node.source.hash(&mut h);
    node.css.hash(&mut h);
    node.head.hash(&mut h);
    node.props.hash(&mut h);
    node.width.to_bits().hash(&mut h);
    node.height.to_bits().hash(&mut h);
    scale.to_bits().hash(&mut h);
    root.hash(&mut h);
    h.finish()
}

fn request<'a>(node: &'a HtmlNode, scale: f64, root: Option<&'a Path>) -> dm_html::Request<'a> {
    let (markup, url) = match &node.source {
        HtmlSource::Inline(m) => (Some(&**m), None),
        HtmlSource::Url(u) => (None, u.to_str()),
    };
    dm_html::Request {
        markup,
        url,
        css: node.css.as_deref(),
        head: node.head.as_deref(),
        base_dir: root,
        width: node.width.round().max(1.0) as u32,
        height: node.height.round().max(1.0) as u32,
        scale,
        frame: node.frame,
        fps: node.fps,
        duration: node.duration,
        props: node.props.as_deref(),
    }
}

/// The sounds the page of `node` declares at its frame.
pub(crate) fn sounds(
    node: &HtmlNode,
    scale: f64,
    root: Option<&Path>,
) -> Result<Vec<dm_html::Sound>, String> {
    dm_html::sounds(&request(node, scale, root)).map_err(|e| format!("HTML layer: {e:#}"))
}

impl HtmlCache {
    /// The picture of `node` at its frame. `Err` carries what went wrong in the browser.
    pub(crate) fn picture(
        &self,
        node: &HtmlNode,
        scale: f64,
        root: Option<&Path>,
    ) -> Result<Arc<sk::Pixmap>, String> {
        let key = document_key(node, scale, root);
        let frame = node.frame.to_bits();
        let known = |cache: &HtmlCache| {
            node.animated
                .or_else(|| cache.animated.lock().get(&key).copied())
        };
        if known(self) == Some(true) {
            if let Some(p) = self.pictures.lock().get((key, frame)) {
                return Ok(p);
            }
            return self.capture(node, scale, root, key);
        }
        if let Some(p) = self.pictures.lock().get((key, STILL)) {
            return Ok(p);
        }
        // First look at this document: let one thread find out whether it animates.
        let gate = {
            let mut gates = self.gates.lock();
            if gates.len() > 8192 {
                gates.clear();
            }
            gates.entry(key).or_default().clone()
        };
        let guard = gate.lock();
        if known(self) == Some(true) {
            drop(guard);
            if let Some(p) = self.pictures.lock().get((key, frame)) {
                return Ok(p);
            }
            return self.capture(node, scale, root, key);
        }
        if let Some(p) = self.pictures.lock().get((key, STILL)) {
            return Ok(p);
        }
        self.capture(node, scale, root, key)
    }

    fn capture(
        &self,
        node: &HtmlNode,
        scale: f64,
        root: Option<&Path>,
        key: u64,
    ) -> Result<Arc<sk::Pixmap>, String> {
        let request = request(node, scale, root);
        let shot = dm_html::capture(&request).map_err(|e| format!("HTML layer: {e:#}"))?;
        let animated = node.animated.unwrap_or(shot.animated);
        {
            let mut known = self.animated.lock();
            if known.len() > 65_536 {
                known.clear();
            }
            known.insert(key, animated);
        }
        let pixmap = pixmap_from_rgba(shot.width, shot.height, shot.rgba)
            .ok_or_else(|| "HTML layer: the browser returned an empty picture".to_string())?;
        let pixmap = Arc::new(pixmap);
        let slot = if animated {
            node.frame.to_bits()
        } else {
            STILL
        };
        self.pictures.lock().insert((key, slot), pixmap.clone());
        Ok(pixmap)
    }
}
