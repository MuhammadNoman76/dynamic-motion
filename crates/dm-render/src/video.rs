//! Frame-accurate video decoding through FFmpeg, with sequential-read caching so that
//! parallel renderers moving forward through time rarely need to seek.

use parking_lot::Mutex;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Arc;
use tiny_skia as sk;

/// Path to the `ffmpeg` binary (`DMOTION_FFMPEG` overrides).
pub fn ffmpeg_bin() -> String {
    std::env::var("DMOTION_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

/// Path to the `ffprobe` binary (`DMOTION_FFPROBE` overrides).
pub fn ffprobe_bin() -> String {
    std::env::var("DMOTION_FFPROBE").unwrap_or_else(|_| "ffprobe".into())
}

/// Basic stream information.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration: f64,
}

/// Probe a video file with ffprobe.
pub fn probe(path: &Path) -> anyhow::Result<VideoInfo> {
    let out = Command::new(ffprobe_bin())
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate:stream_side_data=rotation:stream_tags=rotate:format=duration",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()
        .map_err(|e| anyhow::anyhow!("cannot run ffprobe ({e}); is FFmpeg installed?"))?;
    anyhow::ensure!(
        out.status.success(),
        "ffprobe failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let text = String::from_utf8_lossy(&out.stdout);
    let mut info = VideoInfo {
        width: 0,
        height: 0,
        fps: 30.0,
        duration: 0.0,
    };
    let mut rotation = 0i64;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "width" => info.width = v.trim().parse().unwrap_or(0),
            "height" => info.height = v.trim().parse().unwrap_or(0),
            "avg_frame_rate" => {
                if let Some((n, d)) = v.trim().split_once('/') {
                    let (n, d): (f64, f64) = (n.parse().unwrap_or(0.0), d.parse().unwrap_or(1.0));
                    if n > 0.0 && d > 0.0 {
                        info.fps = n / d;
                    }
                }
            }
            "duration" => info.duration = v.trim().parse().unwrap_or(0.0),
            "rotation" | "TAG:rotate" => rotation = v.trim().parse::<f64>().unwrap_or(0.0) as i64,
            _ => {}
        }
    }
    if rotation.rem_euclid(180) == 90 {
        std::mem::swap(&mut info.width, &mut info.height);
    }
    anyhow::ensure!(
        info.width > 0 && info.height > 0,
        "no video stream in {}",
        path.display()
    );
    Ok(info)
}

const CACHE_FRAMES: usize = 72;
const MAX_FORWARD_SKIP: i64 = 90;

struct Decoder {
    path: PathBuf,
    width: u32,
    height: u32,
    fps: f64,
    child: Option<Child>,
    stdout: Option<ChildStdout>,
    next: i64,
    cache: VecDeque<(i64, Arc<sk::Pixmap>)>,
    eof_at: Option<i64>,
}

impl Decoder {
    fn new(path: PathBuf, width: u32, height: u32, fps: f64) -> Self {
        Decoder {
            path,
            width,
            height,
            fps,
            child: None,
            stdout: None,
            next: 0,
            cache: VecDeque::new(),
            eof_at: None,
        }
    }

    fn stop(&mut self) {
        self.stdout = None;
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn start(&mut self, index: i64) -> anyhow::Result<()> {
        self.stop();
        let t = index as f64 / self.fps;
        let mut child = Command::new(ffmpeg_bin())
            .args(["-v", "error", "-nostdin", "-ss"])
            .arg(format!("{t:.6}"))
            .arg("-i")
            .arg(&self.path)
            .args(["-an", "-sn", "-vf"])
            .arg(format!(
                "fps={},scale={}:{}:flags=bicubic,format=rgba",
                self.fps, self.width, self.height
            ))
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        self.stdout = child.stdout.take();
        self.child = Some(child);
        self.next = index;
        self.eof_at = None;
        Ok(())
    }

    fn read_one(&mut self) -> Option<sk::Pixmap> {
        let stdout = self.stdout.as_mut()?;
        let mut buf = vec![0u8; self.width as usize * self.height as usize * 4];
        stdout.read_exact(&mut buf).ok()?;
        crate::images::pixmap_from_rgba(self.width, self.height, buf)
    }

    fn cached(&self, index: i64) -> Option<Arc<sk::Pixmap>> {
        self.cache
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, p)| p.clone())
    }

    fn last_before(&self, index: i64) -> Option<Arc<sk::Pixmap>> {
        self.cache
            .iter()
            .filter(|(i, _)| *i < index)
            .max_by_key(|(i, _)| *i)
            .map(|(_, p)| p.clone())
    }

    fn frame(&mut self, index: i64) -> Option<Arc<sk::Pixmap>> {
        let index = index.max(0);
        if let Some(p) = self.cached(index) {
            return Some(p);
        }
        if let Some(end) = self.eof_at {
            if index >= end {
                // Past the end: hold the last frame.
                if let Some(p) = self.last_before(end) {
                    return Some(p);
                }
                if end <= 0 || index == end - 1 {
                    return None;
                }
                return self.frame(end - 1);
            }
        }
        let restart =
            self.child.is_none() || index < self.next || index > self.next + MAX_FORWARD_SKIP;
        if restart && self.start(index).is_err() {
            return None;
        }
        while self.next <= index {
            match self.read_one() {
                Some(p) => {
                    let p = Arc::new(p);
                    self.cache.push_back((self.next, p));
                    if self.cache.len() > CACHE_FRAMES {
                        self.cache.pop_front();
                    }
                    self.next += 1;
                }
                None => {
                    self.eof_at = Some(self.next);
                    self.stop();
                    break;
                }
            }
        }
        self.cached(index).or_else(|| self.last_before(index + 1))
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.stop();
    }
}

type DecoderKey = (PathBuf, u32, u32, u64);

/// Shared decoders and probe results.
#[derive(Default)]
pub struct VideoCache {
    info: Mutex<HashMap<PathBuf, Option<VideoInfo>>>,
    decoders: Mutex<HashMap<DecoderKey, Arc<Mutex<Decoder>>>>,
    warned: Mutex<HashSet<PathBuf>>,
}

impl VideoCache {
    pub fn info(&self, path: &Path) -> Option<VideoInfo> {
        if let Some(i) = self.info.lock().get(path) {
            return *i;
        }
        let r = match probe(path) {
            Ok(i) => Some(i),
            Err(e) => {
                if self.warned.lock().insert(path.to_path_buf()) {
                    eprintln!("warning: {e}");
                }
                None
            }
        };
        self.info.lock().insert(path.to_path_buf(), r);
        r
    }

    /// The frame shown at `time` seconds, decoded at `fps` and at most `max_w × max_h`.
    pub fn frame(
        &self,
        path: &Path,
        time: f64,
        fps: f64,
        max_w: u32,
        max_h: u32,
    ) -> Option<(VideoInfo, Arc<sk::Pixmap>)> {
        let info = self.info(path)?;
        let scale = (max_w as f64 / info.width as f64)
            .min(max_h as f64 / info.height as f64)
            .min(1.0);
        // Even dimensions keep FFmpeg's scaler happy.
        let w = (((info.width as f64 * scale) as u32) & !1).max(2);
        let h = (((info.height as f64 * scale) as u32) & !1).max(2);
        let key = (path.to_path_buf(), w, h, fps.to_bits());
        let dec = self
            .decoders
            .lock()
            .entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(Decoder::new(path.to_path_buf(), w, h, fps))))
            .clone();
        let index = (time * fps + 1e-6).floor() as i64;
        let frame = dec.lock().frame(index)?;
        Some((info, frame))
    }

    /// Stop all decoder processes.
    pub fn clear(&self) {
        self.decoders.lock().clear();
    }
}
