//! # dm-preview
//!
//! A real-time preview player for compositions: background multi-threaded pre-rendering,
//! frame cache, scrubbing timeline and keyboard transport controls. With a reload source
//! ([`run_live`]) the player swaps in new versions of the composition while it runs and
//! stays on the current frame - the basis of `dmotion dev`.
//!
//! | Key                | Action                         |
//! |--------------------|--------------------------------|
//! | `Space`            | play / pause                   |
//! | `←` / `→`          | previous / next frame          |
//! | `Shift` + `←`/`→`  | jump 10 frames                 |
//! | `Home` / `End`     | first / last frame             |
//! | `L`                | toggle looping                 |
//! | `S`                | save the current frame as PNG  |
//! | click/drag bar     | scrub                          |
//! | `Esc`              | quit                           |

use anyhow::{Context, Result};
use dm_core::Color;
use dm_render::fonts::FontSystem;
use dm_render::{Pixmap, RenderOptions, Renderer};
use dm_scene::{Resolved, TextAlign, build::*};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use parking_lot::Mutex;
use rayon::prelude::*;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const BAR_H: usize = 44;
const CACHE_BUDGET_BYTES: usize = 1536 * 1024 * 1024;

/// Preview settings.
#[derive(Clone, Debug)]
pub struct PreviewOptions {
    /// Render scale; `None` fits the composition into 1280×720.
    pub scale: Option<f64>,
    pub start_frame: u32,
    pub autoplay: bool,
    pub looping: bool,
    /// Where `S` saves snapshots.
    pub snapshot_dir: PathBuf,
    pub asset_root: Option<PathBuf>,
}

/// Polled a few times per second by [`run_live`]. Returns `None` while nothing changed,
/// `Some(Ok(_))` with the new version of the composition, or `Some(Err(_))` when the
/// source changed but is broken (the player keeps showing the last good version and
/// displays the error).
pub type Reload = Box<dyn FnMut() -> Option<Result<Resolved>>>;

/// File the playhead is saved to and restored from when `DMOTION_PREVIEW_STATE` is set,
/// so a restarted preview continues where the previous one was.
fn state_file() -> Option<PathBuf> {
    std::env::var_os("DMOTION_PREVIEW_STATE")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

impl Default for PreviewOptions {
    fn default() -> Self {
        PreviewOptions {
            scale: None,
            start_frame: 0,
            autoplay: true,
            looping: true,
            snapshot_dir: PathBuf::from("out"),
            asset_root: None,
        }
    }
}

struct FrameCache {
    frames: HashMap<u32, Arc<Vec<u32>>>,
    order: VecDeque<u32>,
    cap: usize,
}

impl FrameCache {
    fn get(&self, f: u32) -> Option<Arc<Vec<u32>>> {
        self.frames.get(&f).cloned()
    }

    fn insert(&mut self, f: u32, buf: Arc<Vec<u32>>) {
        if self.frames.insert(f, buf).is_none() {
            self.order.push_back(f);
        }
        while self.order.len() > self.cap {
            if let Some(old) = self.order.pop_front() {
                self.frames.remove(&old);
            }
        }
    }
}

/// Convert a premultiplied pixmap to 0RGB, compositing transparency over a checkerboard.
fn to_0rgb(p: &Pixmap) -> Vec<u32> {
    let w = p.width() as usize;
    p.data()
        .chunks_exact(4)
        .enumerate()
        .map(|(i, c)| {
            let (x, y) = (i % w, i / w);
            let a = c[3] as u32;
            let (mut r, mut g, mut b) = (c[0] as u32, c[1] as u32, c[2] as u32);
            if a < 255 {
                let bg = if ((x / 12) + (y / 12)) % 2 == 0 {
                    58
                } else {
                    38
                };
                let inv = 255 - a;
                r += bg * inv / 255;
                g += bg * inv / 255;
                b += bg * inv / 255;
            }
            (r.min(255) << 16) | (g.min(255) << 8) | b.min(255)
        })
        .collect()
}

/// Everything that belongs to one version of the composition.
struct Player {
    comp: Arc<Resolved>,
    renderer: Arc<Renderer>,
    cache: Arc<Mutex<FrameCache>>,
    playhead: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    prefetch: Option<std::thread::JoinHandle<()>>,
    vw: usize,
    vh: usize,
    win_w: usize,
    win_h: usize,
    duration: u32,
}

impl Player {
    fn new(
        fonts: &Arc<FontSystem>,
        comp: Resolved,
        opts: &PreviewOptions,
        frame: u32,
        looping: &Arc<AtomicBool>,
    ) -> Result<Player> {
        let meta = comp.meta.clone();
        let scale = opts.scale.unwrap_or_else(|| {
            (1280.0 / meta.width as f64)
                .min(720.0 / meta.height as f64)
                .min(1.0)
        });
        let renderer = Arc::new(Renderer::with_fonts(
            RenderOptions {
                scale,
                motion_blur: None,
                asset_root: opts.asset_root.clone(),
            },
            fonts.clone(),
        ));
        renderer.prepare(&comp)?;
        let (vw, vh) = renderer.output_size(&comp);
        let (vw, vh) = (vw as usize, vh as usize);
        let duration = meta.duration.max(1);
        let cap = (CACHE_BUDGET_BYTES / (vw * vh * 4).max(1)).clamp(8, 4000);
        let cache = Arc::new(Mutex::new(FrameCache {
            frames: HashMap::new(),
            order: VecDeque::new(),
            cap,
        }));
        let comp = Arc::new(comp);
        let playhead = Arc::new(AtomicU32::new(frame.min(duration - 1)));
        let stop = Arc::new(AtomicBool::new(false));

        // Background pre-renderer: keeps the frames ahead of the playhead warm.
        let prefetch = {
            let (cache, comp, renderer, playhead, looping, stop) = (
                cache.clone(),
                comp.clone(),
                renderer.clone(),
                playhead.clone(),
                looping.clone(),
                stop.clone(),
            );
            std::thread::spawn(move || {
                let batch = rayon::current_num_threads().max(2);
                let ahead = (cap as u32 / 2).clamp(8, 240).min(duration);
                while !stop.load(Ordering::Relaxed) {
                    let head = playhead.load(Ordering::Relaxed);
                    let wanted: Vec<u32> = {
                        let c = cache.lock();
                        (0..ahead)
                            .filter_map(|o| {
                                let f = head + o;
                                if f < duration {
                                    Some(f)
                                } else if looping.load(Ordering::Relaxed) {
                                    Some(f % duration)
                                } else {
                                    None
                                }
                            })
                            .filter(|f| !c.frames.contains_key(f))
                            .take(batch)
                            .collect()
                    };
                    if wanted.is_empty() {
                        std::thread::sleep(Duration::from_millis(8));
                        continue;
                    }
                    let rendered: Vec<(u32, Arc<Vec<u32>>)> = wanted
                        .par_iter()
                        .map(|&f| (f, Arc::new(to_0rgb(&renderer.render(&comp, f as f64)))))
                        .collect();
                    let mut c = cache.lock();
                    for (f, b) in rendered {
                        c.insert(f, b);
                    }
                }
            })
        };
        Ok(Player {
            comp,
            renderer,
            cache,
            playhead,
            stop,
            prefetch: Some(prefetch),
            vw,
            vh,
            win_w: vw.max(480),
            win_h: vh + BAR_H,
            duration,
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.prefetch.take() {
            let _ = h.join();
        }
    }
}

fn open_window(title: &str, w: usize, h: usize) -> Result<Window> {
    let mut window =
        Window::new(title, w, h, WindowOptions::default()).context("cannot open preview window")?;
    window.set_target_fps(240);
    Ok(window)
}

/// Open a preview window and block until it is closed.
pub fn run(fonts: Arc<FontSystem>, comp: Resolved, opts: PreviewOptions) -> Result<()> {
    run_live(fonts, comp, opts, None)
}

/// Like [`run`], and swap in new versions of the composition as `reload` delivers them.
/// The playhead, play state and (when the size is unchanged) the window are kept.
pub fn run_live(
    fonts: Arc<FontSystem>,
    comp: Resolved,
    opts: PreviewOptions,
    mut reload: Option<Reload>,
) -> Result<()> {
    let state = state_file();
    let start = state
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(opts.start_frame);
    let looping = Arc::new(AtomicBool::new(opts.looping));
    let mut player = Player::new(&fonts, comp, &opts, start, &looping)?;
    let hud = Renderer::with_fonts(RenderOptions::default(), fonts.clone());
    let title = |p: &Player| format!("Dynamic Motion — {}", p.comp.meta.id);
    let mut window = open_window(&title(&player), player.win_w, player.win_h)?;

    let mut frame = player.playhead.load(Ordering::Relaxed);
    let mut playing = opts.autoplay;
    let mut last = Instant::now();
    let mut acc = 0.0f64;
    let mut buffer = vec![0u32; player.win_w * player.win_h];
    let mut hud_cache: Option<(String, Arc<Vec<u32>>, usize, usize)> = None;
    let mut fps_meter = (Instant::now(), 0u32, 0.0f64);
    let mut status = String::new();
    let mut status_until = Instant::now();
    let mut last_poll = Instant::now();
    let mut saved_frame = (u32::MAX, Instant::now());

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64();
        last = now;

        // Hot reload.
        if now.duration_since(last_poll) >= Duration::from_millis(120) {
            last_poll = now;
            match reload.as_mut().and_then(|r| r()) {
                Some(Ok(next)) => match Player::new(&fonts, next, &opts, frame, &looping) {
                    Ok(p) => {
                        let resized = (p.win_w, p.win_h) != (player.win_w, player.win_h);
                        player = p;
                        frame = frame.min(player.duration - 1);
                        if resized {
                            window = open_window(&title(&player), player.win_w, player.win_h)?;
                            buffer = vec![0u32; player.win_w * player.win_h];
                            hud_cache = None;
                        } else {
                            window.set_title(&title(&player));
                        }
                        status = "reloaded".into();
                        status_until = now + Duration::from_secs(2);
                    }
                    Err(e) => {
                        eprintln!("error: {e:#}");
                        status = format!("error: {e:#}");
                        status_until = now + Duration::from_secs(30);
                    }
                },
                Some(Err(e)) => {
                    eprintln!("error: {e:#}");
                    status = format!("error: {}", first_line(&format!("{e:#}")));
                    status_until = now + Duration::from_secs(30);
                }
                None => {}
            }
            if let Some(problem) = player.renderer.take_error() {
                status = format!("error: {}", first_line(&problem));
                status_until = now + Duration::from_secs(30);
            }
        }
        let (vw, vh, win_w, win_h, duration) = (
            player.vw,
            player.vh,
            player.win_w,
            player.win_h,
            player.duration,
        );
        let meta = &player.comp.meta;
        let shift = window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift);
        let step = if shift { 10 } else { 1 };

        if window.is_key_pressed(Key::Space, KeyRepeat::No) {
            playing = !playing;
            acc = 0.0;
        }
        if window.is_key_pressed(Key::Right, KeyRepeat::Yes) {
            playing = false;
            frame = (frame + step).min(duration - 1);
        }
        if window.is_key_pressed(Key::Left, KeyRepeat::Yes) {
            playing = false;
            frame = frame.saturating_sub(step);
        }
        if window.is_key_pressed(Key::Home, KeyRepeat::No) {
            frame = 0;
        }
        if window.is_key_pressed(Key::End, KeyRepeat::No) {
            frame = duration - 1;
            playing = false;
        }
        if window.is_key_pressed(Key::L, KeyRepeat::No) {
            let l = !looping.load(Ordering::Relaxed);
            looping.store(l, Ordering::Relaxed);
            status = format!("loop {}", if l { "on" } else { "off" });
            status_until = now + Duration::from_secs(2);
        }
        if window.is_key_pressed(Key::S, KeyRepeat::No) {
            let full = Renderer::with_fonts(
                RenderOptions {
                    asset_root: opts.asset_root.clone(),
                    ..Default::default()
                },
                fonts.clone(),
            );
            let path = opts
                .snapshot_dir
                .join(format!("{}-{:05}.png", meta.id, frame));
            let _ = std::fs::create_dir_all(&opts.snapshot_dir);
            status = match full.render(&player.comp, frame as f64).save_png(&path) {
                Ok(()) => format!("saved {}", path.display()),
                Err(e) => format!("save failed: {e}"),
            };
            status_until = now + Duration::from_secs(3);
        }
        if window.get_mouse_down(MouseButton::Left) {
            if let Some((mx, my)) = window.get_mouse_pos(MouseMode::Clamp) {
                if my as usize >= vh {
                    let t = (mx as f64 / win_w as f64).clamp(0.0, 1.0);
                    frame = ((t * (duration - 1) as f64).round() as u32).min(duration - 1);
                    playing = false;
                }
            }
        }

        if playing {
            acc += dt * meta.fps;
            let adv = acc.floor();
            acc -= adv;
            let mut next = frame as u64 + adv as u64;
            if next >= duration as u64 {
                if looping.load(Ordering::Relaxed) {
                    next %= duration as u64;
                } else {
                    next = duration as u64 - 1;
                    playing = false;
                }
            }
            frame = next as u32;
        }
        player.playhead.store(frame, Ordering::Relaxed);
        if let Some(file) = &state {
            if saved_frame.0 != frame && saved_frame.1.elapsed() >= Duration::from_millis(250) {
                let _ = std::fs::write(file, frame.to_string());
                saved_frame = (frame, Instant::now());
            }
        }

        let cached = player.cache.lock().get(frame);
        let img = match cached {
            Some(b) => b,
            None => {
                let b = Arc::new(to_0rgb(&player.renderer.render(&player.comp, frame as f64)));
                player.cache.lock().insert(frame, b.clone());
                b
            }
        };

        // Video area.
        buffer.fill(0x0011_1318);
        let x_off = (win_w - vw) / 2;
        for y in 0..vh {
            let src = &img[y * vw..(y + 1) * vw];
            buffer[y * win_w + x_off..y * win_w + x_off + vw].copy_from_slice(src);
        }

        // Timeline bar.
        let cached_frames: Vec<u32> = player.cache.lock().frames.keys().copied().collect();
        draw_bar(
            &mut buffer,
            win_w,
            vh,
            frame,
            duration,
            &cached_frames,
            playing,
        );

        // HUD text (re-rendered only when it changes).
        fps_meter.1 += 1;
        if fps_meter.0.elapsed() >= Duration::from_millis(500) {
            fps_meter.2 = fps_meter.1 as f64 / fps_meter.0.elapsed().as_secs_f64();
            fps_meter = (Instant::now(), 0, fps_meter.2);
        }
        let secs = frame as f64 / meta.fps;
        let mut label = format!(
            "{}  {:02}:{:05.2}   frame {} / {}   {:.0} fps   {}",
            if playing { "▶" } else { "❚❚" },
            (secs / 60.0).floor() as u32,
            secs % 60.0,
            frame,
            duration - 1,
            fps_meter.2,
            if looping.load(Ordering::Relaxed) {
                "⟲"
            } else {
                ""
            }
        );
        if now < status_until {
            label.push_str("   ·   ");
            label.push_str(&status);
        }
        if hud_cache.as_ref().map(|h| &h.0) != Some(&label) {
            let hw = win_w.min(1600);
            let failed = now < status_until && status.starts_with("error");
            let node = text(label.clone())
                .font_size(15.0)
                .font("Segoe UI")
                .fill(Color::hex(if failed { "#fca5a5" } else { "#e5e7eb" }))
                .align(TextAlign::Left)
                .at(12.0, 22.0);
            let p = hud.render_node(&node, hw as u32, 30, Color::TRANSPARENT, meta.fps);
            hud_cache = Some((label, Arc::new(alpha_only(&p)), hw, 30));
        }
        if let Some((_, glyphs, hw, hh)) = &hud_cache {
            blit_text(&mut buffer, win_w, glyphs, *hw, *hh, 0, vh + 10);
        }

        window
            .update_with_buffer(&buffer, win_w, win_h)
            .context("preview window update failed")?;
    }
    if let Some(file) = &state {
        let _ = std::fs::write(file, frame.to_string());
    }
    Ok(())
}

fn first_line(s: &str) -> String {
    let line = s.lines().next().unwrap_or_default();
    line.chars().take(160).collect()
}

fn alpha_only(p: &Pixmap) -> Vec<u32> {
    p.data()
        .chunks_exact(4)
        .map(|c| ((c[3] as u32) << 24) | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32)
        .collect()
}

fn blit_text(buf: &mut [u32], bw: usize, src: &[u32], sw: usize, sh: usize, x0: usize, y0: usize) {
    for y in 0..sh {
        let by = y0 + y;
        if by * bw >= buf.len() {
            break;
        }
        for x in 0..sw.min(bw - x0) {
            let s = src[y * sw + x];
            let a = s >> 24;
            if a == 0 {
                continue;
            }
            let d = &mut buf[by * bw + x0 + x];
            let blend = |sc: u32, dc: u32| sc + dc * (255 - a) / 255;
            let r = blend((s >> 16) & 255, (*d >> 16) & 255).min(255);
            let g = blend((s >> 8) & 255, (*d >> 8) & 255).min(255);
            let b = blend(s & 255, *d & 255).min(255);
            *d = (r << 16) | (g << 8) | b;
        }
    }
}

fn draw_bar(
    buf: &mut [u32],
    w: usize,
    top: usize,
    frame: u32,
    duration: u32,
    cached: &[u32],
    playing: bool,
) {
    for px in buf[top * w..(top + BAR_H) * w].iter_mut() {
        *px = 0x0017_1a21;
    }
    let track_y = top + 4;
    let x_of = |f: u32| -> usize {
        if duration <= 1 {
            0
        } else {
            (f as f64 / (duration - 1) as f64 * (w - 1) as f64) as usize
        }
    };
    // Cached frames strip.
    for &f in cached {
        let x = x_of(f);
        for y in track_y..track_y + 2 {
            buf[y * w + x] = 0x0034_3a46;
        }
    }
    // Progress.
    let px = x_of(frame);
    let accent = if playing { 0x0063_66f1 } else { 0x00a5_b4fc };
    for y in track_y + 2..track_y + 6 {
        for x in 0..=px {
            buf[y * w + x] = accent;
        }
    }
    // Playhead.
    for y in top..top + BAR_H {
        for x in px.saturating_sub(1)..=(px + 1).min(w - 1) {
            buf[y * w + x] = 0x00ff_ffff;
        }
    }
}
