//! The parallel render → encode pipeline.

use crate::codec::Codec;
use crate::ffmpeg::{FfmpegSink, fps_arg};
use anyhow::{Context, Result, bail};
use dm_render::{Renderer, to_straight_rgba};
use dm_scene::{AudioEmitter, Resolved, collect_audio, collect_sound_layers};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

/// What and how to export.
#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// Output file (or directory for PNG sequences).
    pub output: PathBuf,
    /// Codec; guessed from the extension when `None` (H.264 otherwise).
    pub codec: Option<Codec>,
    /// Constant rate factor (lower = better quality, bigger file).
    pub crf: Option<u32>,
    /// Encoder speed preset (e.g. `slow`, `medium`, `veryfast` for x264/x265).
    pub preset: Option<String>,
    /// Inclusive frame range; the whole composition when `None`.
    pub frames: Option<(u32, u32)>,
    /// Worker threads; `0` = one per CPU core.
    pub concurrency: usize,
    /// Include sound: the composition's audio tracks plus every sound and video clip in
    /// the scene.
    pub audio: bool,
}

impl ExportOptions {
    pub fn new(output: impl Into<PathBuf>) -> Self {
        ExportOptions {
            output: output.into(),
            codec: None,
            crf: None,
            preset: None,
            frames: None,
            concurrency: 0,
            audio: true,
        }
    }
}

/// Progress report, delivered in frame order.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub done: u32,
    pub total: u32,
    pub elapsed: Duration,
}

impl Progress {
    pub fn fps(&self) -> f64 {
        self.done as f64 / self.elapsed.as_secs_f64().max(1e-6)
    }
}

/// Summary of a finished export.
#[derive(Clone, Debug)]
pub struct ExportStats {
    pub output: PathBuf,
    pub codec: Codec,
    pub frames: u32,
    pub width: u32,
    pub height: u32,
    pub elapsed: Duration,
    /// Whether the file has a soundtrack.
    pub has_audio: bool,
}

impl ExportStats {
    pub fn fps(&self) -> f64 {
        self.frames as f64 / self.elapsed.as_secs_f64().max(1e-6)
    }
}

/// Render a single frame to a PNG file.
pub fn render_still(renderer: &Renderer, comp: &Resolved, frame: f64, path: &Path) -> Result<()> {
    renderer.prepare(comp)?;
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir)?;
        }
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    if ext != "png" {
        bail!("stills are written as PNG; use a .png output path (got .{ext})");
    }
    let p = renderer.render(comp, frame);
    p.save_png(path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(())
}

/// Export a composition. `on_progress` is called on the calling thread after every
/// encoded frame.
pub fn export(
    renderer: &Renderer,
    comp: &Resolved,
    opts: &ExportOptions,
    mut on_progress: impl FnMut(Progress),
) -> Result<ExportStats> {
    renderer.prepare(comp)?;
    let codec = opts
        .codec
        .or_else(|| Codec::from_path(&opts.output))
        .unwrap_or(Codec::H264);
    let mut output = opts.output.clone();
    if codec == Codec::Png {
        // `frames.png` -> directory `frames/` holding `frame-00000.png`, ...
        if output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            output.set_extension("");
        }
    } else if output.extension().is_none() {
        output.set_extension(codec.extension());
    }

    let last = comp.meta.duration.saturating_sub(1);
    let (start, end) = match opts.frames {
        Some((a, b)) => (a.min(last), b.min(last)),
        None => (0, last),
    };
    if end < start {
        bail!("empty frame range {start}-{end}");
    }
    let total = end - start + 1;
    let (w, h) = renderer.output_size(comp);
    let alpha = comp.meta.background.a < 1.0 && codec.supports_alpha();

    let workers = if opts.concurrency == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    } else {
        opts.concurrency
    }
    .clamp(1, 256);

    let soundtrack = if opts.audio && codec.supports_audio() {
        mix_soundtrack(renderer, comp, start, end, workers)?
    } else {
        None
    };

    let mut sink = match codec {
        Codec::Png => {
            std::fs::create_dir_all(&output)
                .with_context(|| format!("cannot create {}", output.display()))?;
            None
        }
        _ => {
            if let Some(dir) = output.parent() {
                if !dir.as_os_str().is_empty() {
                    std::fs::create_dir_all(dir)?;
                }
            }
            let args = ffmpeg_args(
                comp,
                opts,
                codec,
                &output,
                (w, h),
                (start, end),
                alpha,
                soundtrack.as_ref().map(|t| t.0.as_path()),
            );
            Some(FfmpegSink::spawn(&args)?)
        }
    };

    let window = (workers * 2) as u32;

    let next = AtomicU32::new(0);
    let failed = AtomicBool::new(false);
    let written = Mutex::new(0u32);
    let cv = Condvar::new();
    let t0 = Instant::now();
    let (tx, rx) = mpsc::sync_channel::<(u32, Result<Vec<u8>>)>(window as usize);
    let png_dir = output.clone();

    let mut write_err: Option<anyhow::Error> = None;
    std::thread::scope(|s| {
        for _ in 0..workers {
            let tx = tx.clone();
            let (next, failed, written, cv, png_dir) = (&next, &failed, &written, &cv, &png_dir);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= total || failed.load(Ordering::SeqCst) {
                        break;
                    }
                    {
                        let mut wr = written.lock().expect("lock");
                        while i >= *wr + window && !failed.load(Ordering::SeqCst) {
                            wr = cv.wait(wr).expect("lock");
                        }
                    }
                    if failed.load(Ordering::SeqCst) {
                        break;
                    }
                    let frame = start + i;
                    let pm = renderer.render(comp, frame as f64);
                    let payload = if codec == Codec::Png {
                        let path = png_dir.join(format!("frame-{frame:05}.png"));
                        pm.save_png(&path)
                            .map(|_| Vec::new())
                            .map_err(|e| anyhow::anyhow!("cannot write {}: {e}", path.display()))
                    } else if alpha {
                        Ok(to_straight_rgba(&pm))
                    } else {
                        Ok(pm.take())
                    };
                    if tx.send((i, payload)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);

        let mut pending: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        let mut expect = 0u32;
        for (i, payload) in rx.iter() {
            match payload {
                Ok(bytes) => {
                    pending.insert(i, bytes);
                }
                Err(e) => {
                    write_err = Some(e);
                    break;
                }
            }
            while let Some(bytes) = pending.remove(&expect) {
                if let Some(sink) = sink.as_mut() {
                    if let Err(e) = sink.write(&bytes) {
                        write_err = Some(e);
                        break;
                    }
                }
                expect += 1;
                *written.lock().expect("lock") = expect;
                cv.notify_all();
                on_progress(Progress {
                    done: expect,
                    total,
                    elapsed: t0.elapsed(),
                });
            }
            if write_err.is_some() {
                break;
            }
        }
        if write_err.is_some() {
            failed.store(true, Ordering::SeqCst);
            cv.notify_all();
            // Drain so blocked workers can exit.
            for _ in rx.iter() {}
        }
    });

    renderer.release_media();
    if let Some(e) = write_err {
        if let Some(s) = sink {
            s.kill();
        }
        return Err(e);
    }
    // A frame that could not be drawn completely (a missing download, no browser for an
    // HTML layer) makes the whole export an error rather than a silently wrong file.
    if let Some(problem) = renderer.take_error() {
        if let Some(s) = sink {
            s.kill();
        }
        bail!("{problem}");
    }
    if let Some(s) = sink {
        s.finish()?;
    }
    Ok(ExportStats {
        output,
        codec,
        frames: total,
        width: w,
        height: h,
        elapsed: t0.elapsed(),
        has_audio: soundtrack.is_some(),
    })
}

/// A file that is removed when the export is over.
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Mix everything audible in frames `[start, end]` into a temporary WAV file. `None` when
/// the range is silent.
fn mix_soundtrack(
    renderer: &Renderer,
    comp: &Resolved,
    start: u32,
    end: u32,
    workers: usize,
) -> Result<Option<TempFile>> {
    let fps = comp.meta.fps;
    let root = renderer.options.asset_root.as_deref();
    let total = (end - start + 1) as usize;
    let mut segments = dm_audio::track_segments(&comp.audio, fps, comp.meta.duration, start, root);

    // Follow the sounds in the scene through the exported range. Scene functions are
    // cheap compared to rasterizing, so this pass costs little.
    let chunk = total.div_ceil(workers.min(total).max(1));
    let mut frames: Vec<Vec<AudioEmitter>> = Vec::with_capacity(total);
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..total)
            .step_by(chunk)
            .map(|from| {
                s.spawn(move || {
                    (from..(from + chunk).min(total))
                        .map(|i| {
                            let scene = comp.node_at((start as usize + i) as f64);
                            let mut found = Vec::new();
                            collect_audio(&scene, &mut found);
                            // Sounds inside browser-rendered components are only known
                            // to the browser.
                            let mut pages = Vec::new();
                            collect_sound_layers(&scene, &mut pages);
                            for page in pages {
                                found.extend(renderer.html_sounds(page));
                            }
                            found
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for h in handles {
            frames.extend(h.join().expect("audio scan thread panicked"));
        }
    });
    segments.extend(dm_audio::scene_segments(&frames, fps, root));
    if segments.is_empty() {
        return Ok(None);
    }

    let samples = dm_audio::mix(&segments, total as f64 / fps);
    if samples.iter().all(|s| *s == 0.0) {
        return Ok(None);
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let file = TempFile(
        std::env::temp_dir().join(format!("dmotion-audio-{}-{nanos}.wav", std::process::id())),
    );
    dm_audio::write_wav(&file.0, &samples)?;
    Ok(Some(file))
}

#[allow(clippy::too_many_arguments)]
fn ffmpeg_args(
    comp: &Resolved,
    opts: &ExportOptions,
    codec: Codec,
    output: &Path,
    (w, h): (u32, u32),
    (start, end): (u32, u32),
    alpha: bool,
    soundtrack: Option<&Path>,
) -> Vec<String> {
    let fps = fps_arg(comp.meta.fps);
    let mut a: Vec<String> = [
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    a.push(format!("{w}x{h}"));
    a.extend([
        "-framerate".into(),
        fps.clone(),
        "-i".into(),
        "pipe:0".into(),
    ]);

    if let Some(wav) = soundtrack {
        a.extend(["-i".into(), wav.to_string_lossy().into_owned()]);
    }

    // Video filter chain.
    let pix_fmt = codec.pix_fmt(alpha);
    let mut vf = String::from("[0:v]");
    if codec.needs_even_size() && (w % 2 == 1 || h % 2 == 1) {
        vf.push_str("pad=ceil(iw/2)*2:ceil(ih/2)*2,");
    }
    match codec {
        Codec::Gif => vf.push_str(
            "split[g0][g1];[g0]palettegen=stats_mode=diff:reserve_transparent=1[pal];[g1][pal]paletteuse=dither=sierra2_4a:diff_mode=rectangle",
        ),
        _ => vf.push_str(&format!(
            "scale=out_color_matrix=bt709:out_range=tv,format={pix_fmt}"
        )),
    }
    vf.push_str("[vout]");

    a.extend(["-filter_complex".into(), vf, "-map".into(), "[vout]".into()]);
    if soundtrack.is_some() {
        a.extend(["-map".into(), "1:a".into()]);
        a.extend(codec.audio_args());
    }
    a.extend(codec.encoder_args(opts.crf, opts.preset.as_deref()));
    a.extend(["-r".into(), fps]);
    let secs = total_secs(start, end, comp.meta.fps);
    a.extend(["-t".into(), format!("{secs:.6}")]);
    a.push(output.to_string_lossy().into_owned());
    a
}

fn total_secs(start: u32, end: u32, fps: f64) -> f64 {
    (end + 1 - start) as f64 / fps
}
