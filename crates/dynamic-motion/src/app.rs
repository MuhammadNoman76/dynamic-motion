//! The command-line application every Dynamic Motion project gets for free.

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use dm_core::Color;
use dm_export::{Codec, ExportOptions};
use dm_render::fonts::FontSystem;
use dm_render::{MotionBlur, RenderOptions, Renderer};
use dm_scene::{Composition, GoogleFont, Resolved};
use indicatif::{ProgressBar, ProgressStyle};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// Delivers new versions of the compositions while the preview runs: `None` while
/// nothing changed, `Some(Err(_))` when the source changed but is broken.
type LiveSource = Box<dyn FnMut() -> Option<Result<Vec<Composition>>>>;

/// A registry of compositions with a full CLI (`list`, `preview`, `render`, `still`,
/// `bench`, `fonts`).
#[derive(Default)]
pub struct App {
    compositions: Vec<Composition>,
    fonts: Vec<PathBuf>,
    google_fonts: Vec<GoogleFont>,
    asset_root: Option<PathBuf>,
    name: Option<String>,
    live: Option<LiveSource>,
    checks: Vec<Box<dyn Fn() -> Option<String>>>,
}

#[derive(Parser)]
#[command(
    version,
    about = "Dynamic Motion - programmatic video, rendered natively.",
    long_about = None
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// List compositions.
    List,
    /// Open the real-time preview player (default when no command is given).
    #[command(alias = "dev")]
    Preview(PreviewArgs),
    /// Render a video file.
    Render(RenderArgs),
    /// Render a single frame to PNG.
    Still(StillArgs),
    /// Measure render speed without encoding.
    Bench(BenchArgs),
    /// List the font families available to the renderer.
    Fonts,
}

#[derive(Args, Clone, Default)]
struct Common {
    /// Composition id (defaults to the first composition).
    id: Option<String>,
    /// Input props as JSON, or a path to a JSON file.
    #[arg(long)]
    props: Option<String>,
    /// Resolution multiplier (e.g. 0.5 for drafts, 2 for 4K from 1080p).
    #[arg(long)]
    scale: Option<f64>,
}

#[derive(Args, Clone, Default)]
struct PreviewArgs {
    #[command(flatten)]
    common: Common,
    /// Start at this frame.
    #[arg(long, default_value_t = 0)]
    frame: u32,
    /// Start paused.
    #[arg(long)]
    paused: bool,
}

#[derive(Args, Clone)]
struct RenderArgs {
    #[command(flatten)]
    common: Common,
    /// Output file (default: out/<id>.<ext>). PNG sequences go into a directory.
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// h264 | h265 | vp9 | av1 | prores | prores4444 | gif | png
    #[arg(short, long)]
    codec: Option<Codec>,
    /// Quality (constant rate factor, lower is better).
    #[arg(long)]
    crf: Option<u32>,
    /// Encoder preset (x264/x265: ultrafast..veryslow).
    #[arg(long)]
    preset: Option<String>,
    /// Frame range, e.g. `0-89` or `120`.
    #[arg(long)]
    frames: Option<String>,
    /// Render threads (default: all cores).
    #[arg(short = 'j', long, default_value_t = 0)]
    concurrency: usize,
    /// Motion blur sub-samples per frame (e.g. 8, 16). Enables motion blur.
    #[arg(long, num_args = 0..=1, default_missing_value = "8")]
    motion_blur: Option<u32>,
    /// Motion blur shutter angle in degrees.
    #[arg(long, default_value_t = 180.0)]
    shutter: f64,
    /// Transparent background (for vp9, prores4444, png, gif).
    #[arg(long)]
    transparent: bool,
    /// Do not include audio.
    #[arg(long)]
    no_audio: bool,
    /// No progress bar.
    #[arg(short, long)]
    quiet: bool,
}

#[derive(Args, Clone)]
struct StillArgs {
    #[command(flatten)]
    common: Common,
    /// Frame number.
    #[arg(long, default_value_t = 0)]
    frame: u32,
    /// Output PNG (default: out/<id>-<frame>.png).
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Motion blur sub-samples.
    #[arg(long, num_args = 0..=1, default_missing_value = "8")]
    motion_blur: Option<u32>,
    #[arg(long)]
    transparent: bool,
}

#[derive(Args, Clone)]
struct BenchArgs {
    #[command(flatten)]
    common: Common,
    /// Number of frames to render.
    #[arg(long, default_value_t = 120)]
    frames: u32,
    /// Render threads (default: all cores).
    #[arg(short = 'j', long, default_value_t = 0)]
    concurrency: usize,
}

impl App {
    pub fn new() -> Self {
        App::default()
    }

    /// Register a composition.
    pub fn composition(mut self, c: Composition) -> Self {
        self.compositions.push(c);
        self
    }

    /// Register several compositions.
    pub fn compositions_from(mut self, list: impl IntoIterator<Item = Composition>) -> Self {
        self.compositions.extend(list);
        self
    }

    /// Register a font file, directory or URL available to all compositions.
    pub fn font(mut self, path: impl Into<PathBuf>) -> Self {
        self.fonts.push(path.into());
        self
    }

    /// Make a Google Fonts family available to all compositions. It is downloaded on
    /// first use and cached, so later runs work offline.
    pub fn google_font(mut self, family: impl Into<String>, weights: &[u16]) -> Self {
        self.google_fonts
            .push(GoogleFont::new(family).weights(weights));
        self
    }

    /// Hot reload: `source` is polled while the preview runs and hands over new versions
    /// of the compositions when the project changed.
    pub fn live(
        mut self,
        source: impl FnMut() -> Option<Result<Vec<Composition>>> + 'static,
    ) -> Self {
        self.live = Some(Box::new(source));
        self
    }

    /// Add a check that runs after every render; returning a message turns the render
    /// into an error. Used by bridges whose frames can fail outside the renderer.
    pub fn check(mut self, check: impl Fn() -> Option<String> + 'static) -> Self {
        self.checks.push(Box::new(check));
        self
    }

    /// Base directory for relative asset paths.
    pub fn asset_root(mut self, dir: impl Into<PathBuf>) -> Self {
        self.asset_root = Some(dir.into());
        self
    }

    /// Program name shown in help output.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn compositions(&self) -> &[Composition] {
        &self.compositions
    }

    /// Parse `std::env::args` and run; exits the process with status 1 on error.
    pub fn run(self) {
        let args: Vec<String> = std::env::args().collect();
        if let Err(e) = self.run_with_args(args) {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
    }

    /// Run with explicit arguments (the first one is the program name).
    pub fn run_with_args<I, S>(mut self, args: I) -> Result<()>
    where
        I: IntoIterator<Item = S>,
        S: Into<std::ffi::OsString> + Clone,
    {
        // Leave no helper processes behind when interrupted.
        let _ = ctrlc::set_handler(|| {
            dm_render::shutdown();
            std::process::exit(130);
        });
        let mut cmd = <Cli as clap::CommandFactory>::command();
        if let Some(n) = &self.name {
            cmd = cmd.name(n.clone()).bin_name(n.clone());
        }
        let matches = cmd.try_get_matches_from(args).unwrap_or_else(|e| e.exit());
        let cli = <Cli as clap::FromArgMatches>::from_arg_matches(&matches)
            .map_err(|e| anyhow!(e.to_string()))?;
        let result = match cli.cmd {
            Some(Cmd::List) => self.list(),
            Some(Cmd::Render(a)) => self.render(a),
            Some(Cmd::Still(a)) => self.still(a),
            Some(Cmd::Bench(a)) => self.bench(a),
            Some(Cmd::Fonts) => self.fonts_cmd(),
            Some(Cmd::Preview(a)) => self.preview(a),
            None => {
                if cfg!(feature = "preview") {
                    self.preview(PreviewArgs::default())
                } else {
                    self.list()
                }
            }
        };
        dm_render::shutdown();
        result
    }

    /// The first problem reported by a registered check.
    fn problem(&self) -> Option<String> {
        self.checks.iter().find_map(|c| c())
    }

    fn font_system(&self) -> Result<Arc<FontSystem>> {
        let fonts = Arc::new(FontSystem::new());
        for f in &self.fonts {
            let p = dm_assets::locate(f, self.asset_root.as_deref())?;
            if p.is_dir() {
                fonts.load_dir(&p);
            } else {
                fonts.load_file(&p)?;
            }
        }
        for g in &self.google_fonts {
            for file in dm_assets::google_font(&g.family, &g.weights, g.italic)? {
                fonts.load_file(&file)?;
            }
        }
        Ok(fonts)
    }

    fn find(&self, id: Option<&str>) -> Result<&Composition> {
        if self.compositions.is_empty() {
            bail!("no compositions registered");
        }
        match id {
            None => Ok(&self.compositions[0]),
            Some(id) => self
                .compositions
                .iter()
                .find(|c| c.id() == id)
                .or_else(|| {
                    self.compositions
                        .iter()
                        .find(|c| c.id().eq_ignore_ascii_case(id))
                })
                .ok_or_else(|| {
                    anyhow!(
                        "no composition {id:?}; available: {}",
                        self.compositions
                            .iter()
                            .map(|c| c.id())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }),
        }
    }

    fn resolve(&self, common: &Common, transparent: bool) -> Result<Resolved> {
        let comp = self.find(common.id.as_deref())?;
        let props = parse_props(common.props.as_deref())?;
        let mut r = comp
            .resolve(props.as_ref())
            .with_context(|| format!("cannot resolve composition {:?}", comp.id()))?;
        if transparent {
            r.meta.background = Color::TRANSPARENT;
        }
        Ok(r)
    }

    fn renderer(
        &self,
        fonts: Arc<FontSystem>,
        scale: Option<f64>,
        mb: Option<MotionBlur>,
    ) -> Renderer {
        Renderer::with_fonts(
            RenderOptions {
                scale: scale.unwrap_or(1.0),
                motion_blur: mb,
                asset_root: self.asset_root.clone(),
            },
            fonts,
        )
    }

    fn list(&self) -> Result<()> {
        if self.compositions.is_empty() {
            println!("No compositions registered.");
            return Ok(());
        }
        println!(
            "{:<24} {:>11} {:>8} {:>8} {:>9}  description",
            "id", "size", "fps", "frames", "seconds"
        );
        for c in &self.compositions {
            let m = &c.meta;
            println!(
                "{:<24} {:>11} {:>8} {:>8} {:>9.2}  {}",
                m.id,
                format!("{}x{}", m.width, m.height),
                trim_float(m.fps),
                m.duration,
                m.seconds(),
                c.description
            );
        }
        Ok(())
    }

    fn fonts_cmd(&self) -> Result<()> {
        let fonts = self.font_system()?;
        for f in fonts.families() {
            println!("{f}");
        }
        Ok(())
    }

    fn render(&self, a: RenderArgs) -> Result<()> {
        let comp = self.resolve(&a.common, a.transparent)?;
        let fonts = self.font_system()?;
        let mb = a.motion_blur.map(|samples| MotionBlur {
            samples: samples.max(1),
            shutter_angle: a.shutter,
        });
        let renderer = self.renderer(fonts, a.common.scale, mb);
        let wants_alpha = comp.meta.background.a < 1.0;
        let codec = match a.codec {
            Some(c) => c,
            None => match a.output.as_deref().and_then(Codec::from_path) {
                // A `.mov` with a transparent background means ProRes 4444.
                Some(Codec::ProRes) if wants_alpha => Codec::ProRes4444,
                Some(c) => c,
                None if wants_alpha => Codec::ProRes4444,
                None => Codec::H264,
            },
        };
        if wants_alpha && !codec.supports_alpha() && !a.quiet {
            eprintln!(
                "note: {codec} has no alpha channel, transparent areas will be black \
                 (use prores4444, vp9, png or gif to keep transparency)"
            );
        }
        let output = a.output.clone().unwrap_or_else(|| {
            let name = if codec == Codec::Png {
                comp.meta.id.clone()
            } else {
                format!("{}.{}", comp.meta.id, codec.extension())
            };
            PathBuf::from("out").join(name)
        });
        let frames = a.frames.as_deref().map(parse_range).transpose()?;
        let opts = ExportOptions {
            output,
            codec: Some(codec),
            crf: a.crf,
            preset: a.preset.clone(),
            frames,
            concurrency: a.concurrency,
            audio: !a.no_audio,
        };
        let (w, h) = renderer.output_size(&comp);
        let total = match frames {
            Some((s, e)) => e.min(comp.meta.duration - 1).saturating_sub(s) + 1,
            None => comp.meta.duration,
        };
        if !a.quiet {
            eprintln!(
                "Rendering {} · {w}×{h} · {} fps · {total} frames · {codec}{}",
                comp.meta.id,
                trim_float(comp.meta.fps),
                if mb.is_some() { " · motion blur" } else { "" }
            );
        }
        let pb = if a.quiet {
            ProgressBar::hidden()
        } else {
            let pb = ProgressBar::new(total as u64);
            pb.set_style(
                ProgressStyle::with_template(
                    "  {bar:40.cyan/blue} {pos:>5}/{len} frames  {per_sec:>9}  eta {eta}",
                )
                .expect("valid template")
                .progress_chars("█▉▊▋▌▍▎▏ "),
            );
            pb
        };
        let stats = dm_export::export(&renderer, &comp, &opts, |p| pb.set_position(p.done as u64));
        pb.finish_and_clear();
        let stats = stats?;
        if let Some(problem) = self.problem() {
            // The file exists but some frames show an error instead of the scene.
            if stats.output.is_file() {
                let _ = std::fs::remove_file(&stats.output);
            }
            bail!("{problem}");
        }
        if !a.quiet {
            let size = std::fs::metadata(&stats.output)
                .map(|m| format!(" · {}", human_bytes(m.len())))
                .unwrap_or_default();
            eprintln!(
                "✓ {} frames in {:.2}s ({:.1} fps){size}{} → {}",
                stats.frames,
                stats.elapsed.as_secs_f64(),
                stats.fps(),
                if stats.has_audio {
                    " · with sound"
                } else {
                    ""
                },
                stats.output.display()
            );
        }
        Ok(())
    }

    fn still(&self, a: StillArgs) -> Result<()> {
        let comp = self.resolve(&a.common, a.transparent)?;
        let fonts = self.font_system()?;
        let mb = a.motion_blur.map(|samples| MotionBlur {
            samples: samples.max(1),
            shutter_angle: 180.0,
        });
        let renderer = self.renderer(fonts, a.common.scale, mb);
        let frame = a.frame.min(comp.meta.duration - 1);
        let out = a.output.clone().unwrap_or_else(|| {
            PathBuf::from("out").join(format!("{}-{frame:05}.png", comp.meta.id))
        });
        let t = Instant::now();
        dm_export::render_still(&renderer, &comp, frame as f64, &out)?;
        if let Some(problem) = renderer.take_error().or_else(|| self.problem()) {
            let _ = std::fs::remove_file(&out);
            bail!("{problem}");
        }
        eprintln!(
            "✓ frame {frame} in {:.0} ms → {}",
            t.elapsed().as_secs_f64() * 1000.0,
            out.display()
        );
        Ok(())
    }

    fn bench(&self, a: BenchArgs) -> Result<()> {
        use std::sync::atomic::{AtomicU32, Ordering};
        let comp = self.resolve(&a.common, false)?;
        let fonts = self.font_system()?;
        let renderer = self.renderer(fonts, a.common.scale, None);
        renderer.prepare(&comp)?;
        let n = a.frames.min(comp.meta.duration).max(1);
        let threads = if a.concurrency == 0 {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        } else {
            a.concurrency
        };
        let (w, h) = renderer.output_size(&comp);
        // Warm caches (fonts, images) with one frame.
        let _ = renderer.render(&comp, 0.0);
        let next = AtomicU32::new(0);
        let t = Instant::now();
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            break;
                        }
                        std::hint::black_box(renderer.render(&comp, i as f64));
                    }
                });
            }
        });
        let secs = t.elapsed().as_secs_f64();
        if let Some(problem) = renderer.take_error().or_else(|| self.problem()) {
            bail!("{problem}");
        }
        println!(
            "{} · {w}×{h} · {n} frames on {threads} threads: {:.2}s → {:.1} fps ({:.1} ms/frame/thread)",
            comp.meta.id,
            secs,
            n as f64 / secs,
            secs * 1000.0 * threads as f64 / n as f64
        );
        Ok(())
    }

    #[cfg(feature = "preview")]
    fn preview(&mut self, a: PreviewArgs) -> Result<()> {
        let comp = self.resolve(&a.common, false)?;
        let fonts = self.font_system()?;
        let live = self.live.take();
        eprintln!(
            "Previewing {}{} - Space: play/pause · ←/→: step · Shift: ×10 · L: loop · S: snapshot · Esc: quit",
            comp.meta.id,
            if live.is_some() {
                " (reloads when files change)"
            } else {
                ""
            }
        );
        // On reload keep showing the same composition, with the same props.
        let reload = live.map(|mut live| {
            let id = comp.meta.id.clone();
            let props = a.common.props.clone();
            Box::new(move || {
                let comps = match live()? {
                    Ok(c) => c,
                    Err(e) => return Some(Err(e)),
                };
                let Some(next) = comps.iter().find(|c| c.id() == id).or(comps.first()) else {
                    return Some(Err(anyhow!("the project has no compositions any more")));
                };
                Some(parse_props(props.as_deref()).and_then(|p| next.resolve(p.as_ref())))
            }) as dm_preview::Reload
        });
        dm_preview::run_live(
            fonts,
            comp,
            dm_preview::PreviewOptions {
                scale: a.common.scale,
                start_frame: a.frame,
                autoplay: !a.paused,
                asset_root: self.asset_root.clone(),
                ..Default::default()
            },
            reload,
        )
    }

    #[cfg(not(feature = "preview"))]
    fn preview(&mut self, _a: PreviewArgs) -> Result<()> {
        bail!("this build has no preview window (enable the `preview` feature)")
    }
}

fn parse_props(arg: Option<&str>) -> Result<Option<Value>> {
    let Some(s) = arg else { return Ok(None) };
    let trimmed = s.trim();
    let text = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        trimmed.to_string()
    } else {
        std::fs::read_to_string(trimmed)
            .with_context(|| format!("--props is neither JSON nor a readable file: {trimmed}"))?
    };
    Ok(Some(
        serde_json::from_str(&text).context("--props is not valid JSON")?,
    ))
}

fn parse_range(s: &str) -> Result<(u32, u32)> {
    let s = s.trim();
    let parse = |v: &str| -> Result<u32> {
        v.trim()
            .parse()
            .map_err(|_| anyhow!("invalid frame number {v:?}"))
    };
    match s.split_once(['-', ':', ',']) {
        Some((a, b)) => {
            let (a, b) = (parse(a)?, parse(b)?);
            if b < a {
                bail!("frame range end {b} is before start {a}");
            }
            Ok((a, b))
        }
        None => {
            let f = parse(s)?;
            Ok((f, f))
        }
    }
}

fn trim_float(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn human_bytes(b: u64) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{:.2} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else {
        format!("{:.0} KB", b / 1e3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("0-89").unwrap(), (0, 89));
        assert_eq!(parse_range("12").unwrap(), (12, 12));
        assert!(parse_range("9-1").is_err());
    }

    #[test]
    fn props_inline() {
        let v = parse_props(Some(r#"{"a": 1}"#)).unwrap().unwrap();
        assert_eq!(v["a"], 1);
        assert!(parse_props(Some("not/a/file.json")).is_err());
    }
}
