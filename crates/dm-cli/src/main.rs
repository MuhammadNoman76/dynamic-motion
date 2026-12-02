//! `dmotion` - render React/TypeScript and JSON video projects, preview them with hot
//! reload, and scaffold new projects.

mod dev;
mod transcribe;

use anyhow::{Context, Result, bail};
use dm_js::{Bridge, BridgeOptions};
use dynamic_motion::App;
use dynamic_motion::project::Project;
use dynamic_motion::templates::{self, Dependency};
use std::path::{Path, PathBuf};

const USAGE: &str = "\
dmotion - Dynamic Motion command line

USAGE:
    dmotion <command> [args]

A project is a React/TypeScript entry file (src/index.tsx) or a JSON timeline (intro.json).

PROJECT COMMANDS:
    dmotion dev     <project> [id]   live preview that reloads when files change
    dmotion preview <project> [id]   [--scale S] [--frame N] [--paused]
    dmotion render  <project> [id]   [-o out.mp4] [--codec h264|h265|vp9|av1|prores|prores4444|gif|png]
                                     [--crf N] [--frames A-B] [--scale S] [--motion-blur [N]] [-j N]
                                     [--props JSON] [--transparent] [--no-audio]
    dmotion still   <project> [id]   [--frame N] [-o frame.png]
    dmotion bench   <project> [id]   [--frames N]
    dmotion list    <project>        list the project's compositions
    dmotion info    <project.json>   summarize a JSON project

    In a Rust project directory, `dmotion dev` rebuilds and restarts the preview on changes.

SCAFFOLDING:
    dmotion new <name> --react [--path DIR]   create a React/TypeScript video project
    dmotion new <name> [--path DIR]           create a Rust video project
    dmotion init [file.json]                  write a starter JSON project (default: intro.json)
                                              (--path points at a local checkout of dynamic-motion)

CAPTIONS:
    dmotion transcribe <audio|video>  speech to captions with Whisper (fetched on first use)
                                      [-o captions.json] [--srt out.srt] [--model base]
                                      [--language auto] [--lines]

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
        Some("transcribe") => transcribe::run(&args[2..]),
        Some(sub @ ("preview" | "render" | "still" | "bench" | "list" | "dev")) => {
            let file = args.get(2).filter(|a| !a.starts_with('-'));
            let Some(file) = file else {
                if sub == "dev" && Path::new("Cargo.toml").is_file() {
                    return dev::watch_cargo_project(&args[2..]);
                }
                bail!("usage: dmotion {sub} <src/index.tsx | project.json> [options]");
            };
            let (rest, workers) = take_js_workers(&args[3..])?;
            let watch = sub == "dev";
            let app = open(Path::new(file), watch, workers)?;
            let mut forwarded = vec![
                "dmotion".to_string(),
                if watch { "preview" } else { sub }.to_string(),
            ];
            forwarded.extend(rest);
            app.run_with_args(forwarded)
        }
        Some(other) => bail!("unknown command {other:?}\n\n{USAGE}"),
    }
}

/// Pull `--js-workers N` out of the arguments meant for the project command.
fn take_js_workers(args: &[String]) -> Result<(Vec<String>, usize)> {
    let mut rest = Vec::with_capacity(args.len());
    let mut workers = 0;
    let mut i = 0;
    while i < args.len() {
        if let Some(v) = args[i].strip_prefix("--js-workers=") {
            workers = v.parse().context("--js-workers needs a number")?;
        } else if args[i] == "--js-workers" {
            i += 1;
            workers = args
                .get(i)
                .and_then(|v| v.parse().ok())
                .context("--js-workers needs a number")?;
        } else {
            rest.push(args[i].clone());
        }
        i += 1;
    }
    Ok((rest, workers))
}

/// Load a project file into an app. With `watch` the app reloads it when it changes.
fn open(path: &Path, watch: bool, js_workers: usize) -> Result<App> {
    if dm_js::is_entry(path) {
        return open_react(path, watch, js_workers);
    }
    let is_json = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !is_json {
        bail!(
            "{} is neither a React/TypeScript entry (.tsx, .jsx, .ts, .js) nor a JSON project",
            path.display()
        );
    }
    let project = Project::load(path)?;
    let root = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut app = App::new()
        .name("dmotion")
        .asset_root(root)
        .composition(project.into_composition());
    if watch {
        let file = path.to_path_buf();
        let mut seen = dev::modified(&file);
        app = app.live(move || {
            let now = dev::modified(&file);
            if now == seen {
                return None;
            }
            seen = now;
            Some(Project::load(&file).map(|p| vec![p.into_composition()]))
        });
    }
    Ok(app)
}

fn open_react(entry: &Path, watch: bool, workers: usize) -> Result<App> {
    let mut options = BridgeOptions::new(entry);
    options.watch = watch;
    options.workers = workers;
    let bridge = Bridge::start(options)?;
    let mut app = App::new()
        .name("dmotion")
        .asset_root(bridge.asset_root())
        .compositions_from(bridge.compositions()?);
    // A component that throws draws an error card; make sure a render does not pass.
    let errors = bridge.clone();
    app = app.check(move || errors.take_error());
    if watch {
        let source = bridge.clone();
        app = app.live(move || source.poll_reload());
    }
    Ok(app)
}

fn init(path: Option<PathBuf>) -> Result<()> {
    let path = path.unwrap_or_else(|| PathBuf::from("intro.json"));
    if path.exists() {
        bail!("{} already exists", path.display());
    }
    std::fs::write(&path, templates::SAMPLE_PROJECT)
        .with_context(|| format!("cannot write {}", path.display()))?;
    println!("Created {}", path.display());
    println!("  dmotion dev {}", path.display());
    println!("  dmotion render {} -o out/intro.mp4", path.display());
    Ok(())
}

fn new_project(args: &[String]) -> Result<()> {
    let mut name: Option<&str> = None;
    let mut local: Option<String> = None;
    let mut react = false;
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
            "--react" | "--tsx" | "--typescript" => react = true,
            "--rust" => react = false,
            a if !a.starts_with('-') && name.is_none() => name = Some(a),
            a => bail!("unexpected argument {a:?}"),
        }
        i += 1;
    }
    let Some(name) = name else {
        bail!("usage: dmotion new <name> [--react] [--path /path/to/dynamic-motion]");
    };
    let dir = PathBuf::from(name);
    let display = dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let absolute = |p: &str| -> Result<String> {
        let abs = std::fs::canonicalize(p).with_context(|| format!("no such directory {p}"))?;
        Ok(abs
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/"))
    };

    if react {
        // Prefer an explicit checkout, then the one this binary was built from.
        let sdk = match &local {
            Some(p) => {
                let root = PathBuf::from(absolute(p)?);
                let nested = root.join("packages").join("react");
                Some(if nested.is_dir() { nested } else { root })
            }
            None => dm_js::sdk_dir(),
        };
        let dep = match &sdk {
            Some(dir) => Dependency::Path(dir.to_string_lossy().replace('\\', "/")),
            None => Dependency::Git(templates::REPO_URL.to_string()),
        };
        templates::scaffold_react(&dir, &display, dep)?;
        println!("Created React video project in {}", dir.display());
        println!("  cd {}", dir.display());
        println!("  npm install");
        println!("  npm run dev                # live preview, reloads as you edit");
        println!("  npm run render             # export out/video.mp4");
        if sdk.is_none() {
            println!();
            println!(
                "note: dynamic-motion is installed from npm. If it is not published \
                 yet, re-run with --path <checkout of dynamic-motion>."
            );
        }
        return Ok(());
    }

    let dep = match local {
        Some(p) => {
            let root = PathBuf::from(absolute(&p)?);
            let nested = root.join("crates").join("dynamic-motion");
            let dir = if nested.is_dir() { nested } else { root };
            Dependency::Path(dir.to_string_lossy().replace('\\', "/"))
        }
        None => Dependency::Git(templates::REPO_URL.to_string()),
    };
    templates::scaffold(&dir, &display, dep)?;
    println!("Created Rust video project in {}", dir.display());
    println!("  cd {}", dir.display());
    println!("  dmotion dev                           # live preview, rebuilds as you edit");
    println!("  cargo run --release -- render Intro   # export out/Intro.mp4");
    Ok(())
}

fn info(file: Option<&String>) -> Result<()> {
    let Some(file) = file else {
        bail!("usage: dmotion info <project.json>");
    };
    if dm_js::is_entry(Path::new(file)) {
        return open(Path::new(file), false, 1)?.run_with_args(["dmotion", "list"]);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_workers_flag_is_extracted() {
        let args: Vec<String> = ["Main", "--js-workers", "3", "-o", "a.mp4", "--js-workers=5"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (rest, workers) = take_js_workers(&args).unwrap();
        assert_eq!(rest, ["Main", "-o", "a.mp4"]);
        assert_eq!(workers, 5);
        assert!(take_js_workers(&["--js-workers".to_string()]).is_err());
    }

    #[test]
    fn unknown_project_types_are_rejected() {
        let err = open(Path::new("video.txt"), false, 0).err().unwrap();
        assert!(err.to_string().contains("neither"));
    }
}
