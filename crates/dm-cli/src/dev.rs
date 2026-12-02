//! `dmotion dev` helpers: change detection and the rebuild-and-restart loop for Rust
//! projects.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

/// Modification time of a file (`None` while it does not exist).
pub fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The newest modification time under the paths that make up a Rust video project.
fn newest(paths: &[&str]) -> Option<SystemTime> {
    fn walk(path: &Path, newest: &mut Option<SystemTime>, depth: u32) {
        let Ok(meta) = std::fs::metadata(path) else {
            return;
        };
        if meta.is_dir() {
            if depth > 12 {
                return;
            }
            let Ok(entries) = std::fs::read_dir(path) else {
                return;
            };
            for e in entries.flatten() {
                let name = e.file_name();
                if name == "target" || name == "node_modules" || name == ".git" || name == "out" {
                    continue;
                }
                walk(&e.path(), newest, depth + 1);
            }
        } else if let Ok(t) = meta.modified() {
            if newest.is_none_or(|n| t > n) {
                *newest = Some(t);
            }
        }
    }
    let mut out = None;
    for p in paths {
        walk(Path::new(p), &mut out, 0);
    }
    out
}

const WATCHED: &[&str] = &["src", "Cargo.toml", "assets", "public", "examples"];

/// Build the project and return its executable, or `None` when the build failed (cargo
/// has already printed why).
fn build() -> Result<Option<PathBuf>> {
    let out = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--message-format=json-render-diagnostics",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .context("cannot run cargo")?;
    if !out.status.success() {
        return Ok(None);
    }
    let mut exe = None;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if msg["reason"] == "compiler-artifact" {
            if let Some(path) = msg["executable"].as_str() {
                exe = Some(PathBuf::from(path));
            }
        }
    }
    if exe.is_none() {
        bail!("this package has no binary to run");
    }
    Ok(exe)
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Rebuild and restart the preview of the Rust project in the current directory whenever
/// its sources change. The playhead survives restarts.
pub fn watch_cargo_project(extra: &[String]) -> Result<()> {
    let state = std::env::temp_dir().join(format!("dmotion-dev-{}.frame", std::process::id()));
    let _ = std::fs::remove_file(&state);
    eprintln!(
        "Watching {} - edit and save to rebuild.",
        WATCHED.join(", ")
    );
    let result = (|| -> Result<()> {
        loop {
            let stamp = newest(WATCHED);
            let mut preview = match build()? {
                Some(exe) => Some(
                    Command::new(&exe)
                        .arg("preview")
                        .args(extra)
                        .env("DMOTION_PREVIEW_STATE", &state)
                        .spawn()
                        .with_context(|| format!("cannot start {}", exe.display()))?,
                ),
                None => {
                    eprintln!("Build failed - waiting for changes.");
                    None
                }
            };
            // Run until the sources change or the window is closed.
            loop {
                std::thread::sleep(Duration::from_millis(250));
                if let Some(child) = preview.as_mut() {
                    if let Some(status) = child.try_wait()? {
                        if status.success() {
                            return Ok(());
                        }
                        bail!("the preview exited with {status}");
                    }
                }
                if newest(WATCHED) != stamp {
                    // Let the editor finish writing before rebuilding.
                    std::thread::sleep(Duration::from_millis(150));
                    if let Some(child) = preview.as_mut() {
                        stop(child);
                    }
                    eprintln!("Change detected - rebuilding.");
                    break;
                }
            }
        }
    })();
    let _ = std::fs::remove_file(&state);
    result
}
