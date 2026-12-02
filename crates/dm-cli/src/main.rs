//! `dmotion` - render JSON video projects and scaffold Rust video projects.

use anyhow::{Context, Result, bail};
use dynamic_motion::App;
use dynamic_motion::project::Project;
use dynamic_motion::templates::{self, Dependency};
use std::path::{Path, PathBuf};

const USAGE: &str = "\
dmotion - Dynamic Motion command line

USAGE:
    dmotion <command> [args]

PROJECT COMMANDS (JSON timeline projects):
    dmotion preview <project.json> [--scale S] [--frame N] [--paused]
    dmotion render  <project.json> [-o out.mp4] [--codec h264|h265|vp9|av1|prores|prores4444|gif|png]
                                   [--crf N] [--frames A-B] [--scale S] [--motion-blur [N]] [-j N]
    dmotion still   <project.json> [--frame N] [-o frame.png]
    dmotion bench   <project.json> [--frames N]
    dmotion info    <project.json>

SCAFFOLDING:
    dmotion init [file.json]          write a starter JSON project (default: intro.json)
    dmotion new <name> [--path DIR]   create a Rust video project
                                      (--path points the dependency at a local checkout)

OTHER:
    dmotion fonts                     list available font families
    dmotion --version
    dmotion help <command>            detailed options for a project command
";

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str);
    match cmd {
        None | Some("-h" | "--help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some("-V" | "--version" | "version") => {
            println!("dmotion {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("help") => match args.get(2) {
            Some(sub) => {
                App::new()
                    .name("dmotion")
                    .run_with_args(["dmotion", sub.as_str(), "--help"])
            }
            None => {
                print!("{USAGE}");
                Ok(())
            }
        },
        Some("init") => init(args.get(2).map(PathBuf::from)),
        Some("new") => new_project(&args[2..]),
        Some("fonts") => App::new().run_with_args(["dmotion", "fonts"]),
        Some("info") => info(args.get(2)),
        Some(sub @ ("preview" | "render" | "still" | "bench")) => {
            let Some(file) = args.get(2).filter(|a| !a.starts_with('-')) else {
                bail!("usage: dmotion {sub} <project.json> [options]");
            };
            let path = PathBuf::from(file);
            let project = Project::load(&path)?;
            let root = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            let app = App::new()
                .name("dmotion")
                .asset_root(root)
                .composition(project.into_composition());
            let mut forwarded = vec!["dmotion".to_string(), sub.to_string()];
            forwarded.extend(args[3..].iter().cloned());
            app.run_with_args(forwarded)
        }
        Some(other) => bail!("unknown command {other:?}\n\n{USAGE}"),
    }
}

fn init(path: Option<PathBuf>) -> Result<()> {
    let path = path.unwrap_or_else(|| PathBuf::from("intro.json"));
    if path.exists() {
        bail!("{} already exists", path.display());
    }
    std::fs::write(&path, templates::SAMPLE_PROJECT)
        .with_context(|| format!("cannot write {}", path.display()))?;
    println!("Created {}", path.display());
    println!("  dmotion preview {}", path.display());
    println!("  dmotion render {} -o out/intro.mp4", path.display());
    Ok(())
}

fn new_project(args: &[String]) -> Result<()> {
    let mut name: Option<&str> = None;
    let mut local: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--path" => {
                local = Some(
                    args.get(i + 1)
                        .cloned()
                        .context("--path needs a directory")?,
                );
                i += 1;
            }
            a if !a.starts_with('-') && name.is_none() => name = Some(a),
            a => bail!("unexpected argument {a:?}"),
        }
        i += 1;
    }
    let Some(name) = name else {
        bail!("usage: dmotion new <name> [--path /path/to/dynamic-motion/crates/dynamic-motion]");
    };
    let dir = PathBuf::from(name);
    let dep = match local {
        Some(p) => {
            let abs =
                std::fs::canonicalize(&p).with_context(|| format!("no such directory {p}"))?;
            let s = abs
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_string();
            Dependency::Path(s)
        }
        None => Dependency::Git(templates::REPO_URL.to_string()),
    };
    let display = dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    templates::scaffold(&dir, &display, dep)?;
    println!("Created Rust video project in {}", dir.display());
    println!("  cd {}", dir.display());
    println!("  cargo run --release                   # live preview");
    println!("  cargo run --release -- render Intro   # export out/Intro.mp4");
    Ok(())
}

fn info(file: Option<&String>) -> Result<()> {
    let Some(file) = file else {
        bail!("usage: dmotion info <project.json>");
    };
    let p = Project::load(Path::new(file))?;
    let frames = p.duration_frames();
    println!("id:        {}", p.id);
    println!("size:      {}x{}", p.width, p.height);
    println!("fps:       {}", p.fps);
    println!("duration:  {frames} frames ({:.2}s)", frames as f64 / p.fps);
    println!("layers:    {}", count(&p.layers));
    println!("audio:     {}", p.audio.len());
    Ok(())
}

fn count(layers: &[dynamic_motion::project::Layer]) -> usize {
    layers
        .iter()
        .map(|l| match &l.kind {
            dynamic_motion::project::LayerKind::Group { layers } => 1 + count(layers),
            _ => 1,
        })
        .sum()
}
