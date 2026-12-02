//! Project templates used by `dmotion new` and `dmotion init`.

use anyhow::{Context, Result, bail};
use std::path::Path;

/// Where a scaffolded project gets the `dynamic-motion` crate from.
pub enum Dependency {
    Git(String),
    Path(String),
}

pub const REPO_URL: &str = "https://github.com/MuhammadNoman76/dynamic-motion";

/// A starter JSON project.
pub const SAMPLE_PROJECT: &str = r##"{
  "id": "Intro",
  "description": "Starter project - edit me and run `dmotion preview intro.json`",
  "width": 1920,
  "height": 1080,
  "fps": 30,
  "duration": 5,
  "timeUnit": "seconds",
  "background": "#0b1020",
  "layers": [
    {
      "type": "circle", "radius": 520,
      "fill": { "radial": { "colors": ["#4f46e555", "#0b102000"] } },
      "position": [{ "t": 0, "v": [700, 500] }, { "t": 5, "v": [1220, 580], "ease": "easeInOutSine" }],
      "blend": "screen"
    },
    {
      "type": "text", "text": "DYNAMIC MOTION", "size": 140, "weight": 800, "letterSpacing": 6,
      "fill": { "linear": { "angle": 90, "colors": ["#e0e7ff", "#a5b4fc", "#67e8f9"] } },
      "position": [960, 500],
      "animate": { "type": "rise", "stagger": 0.04, "duration": 0.6 },
      "exit": { "type": "blur", "duration": 0.5 }
    },
    {
      "type": "rect", "width": 520, "height": 6, "radius": 3, "fill": "#67e8f9",
      "position": [960, 600], "start": 0.6,
      "enter": { "type": "wipe", "duration": 0.6, "ease": "easeInOutCubic" },
      "exit": { "type": "fade", "duration": 0.4 }
    },
    {
      "type": "text", "text": "Programmatic video, rendered natively in Rust", "size": 40,
      "fill": "#94a3b8", "position": [960, 660], "start": 1.0,
      "enter": { "type": "slideUp", "duration": 0.6, "distance": 30 },
      "exit": { "type": "fade", "duration": 0.4 }
    }
  ]
}
"##;

const MAIN_RS: &str = r##"use dynamic_motion::prelude::*;

/// Props can be overridden at render time:
/// `cargo run --release -- render Intro --props '{"title": "Hello"}'`
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct IntroProps {
    title: String,
    subtitle: String,
    accent: Color,
}

impl Default for IntroProps {
    fn default() -> Self {
        IntroProps {
            title: "__NAME__".into(),
            subtitle: "Made with Dynamic Motion".into(),
            accent: Color::hex("#67e8f9"),
        }
    }
}

fn intro(ctx: &FrameCtx, p: &IntroProps) -> Node {
    let c = ctx.center();

    // Title: every glyph springs up with a small stagger.
    let frame = ctx.frame;
    let fps = ctx.fps;
    let title = text(p.title.clone())
        .font_size(130.0)
        .weight(800)
        .letter_spacing(2.0)
        .fill(Paint::linear(90.0, [Color::hex("#e0e7ff"), p.accent]))
        .pos(c)
        .per_glyph(move |g| {
            let s = Spring::new()
                .config(SpringConfig::snappy())
                .delay(g.index as f64 * 2.0)
                .at(frame, fps);
            GlyphStyle::default().offset(0.0, (1.0 - s) * 90.0).opacity(s)
        });

    // Underline that draws itself.
    let draw = ctx.ease(&[15.0, 45.0], &[0.0, 1.0], Easing::InOutCubic);
    let underline = line(-300.0, 0.0, 300.0, 0.0)
        .stroke(p.accent, 6.0)
        .trim(0.5 - draw / 2.0, 0.5 + draw / 2.0)
        .pos(c + vec2(0.0, 100.0));

    let subtitle = ctx.sequence(30.0, ctx.duration, |s| {
        let t = s.ease(&[0.0, 20.0], &[0.0, 1.0], Easing::SMOOTH);
        text(p.subtitle.clone())
            .font_size(38.0)
            .fill(Color::hex("#94a3b8"))
            .pos(c + vec2(0.0, 165.0 + (1.0 - t) * 30.0))
            .opacity(t)
    });

    group([
        ctx.background(Paint::radial([Color::hex("#1e1b4b"), Color::hex("#020617")])),
        title,
        underline,
        subtitle,
    ])
}

fn main() {
    App::new()
        .composition(
            Composition::with_props("Intro", 1920, 1080, 60.0, 180, intro)
                .describe("Animated title card"),
        )
        .run();
}
"##;

const GITIGNORE: &str = "/target\n/out\n";

/// Write a new Rust video project into `dir`.
pub fn scaffold(dir: &Path, name: &str, dep: Dependency) -> Result<()> {
    if dir.exists()
        && dir
            .read_dir()
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
    {
        bail!("{} already exists and is not empty", dir.display());
    }
    let crate_name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let crate_name = if crate_name.is_empty() {
        "my-video".to_string()
    } else {
        crate_name
    };
    let dep_line = match dep {
        Dependency::Git(url) => format!("dynamic-motion = {{ git = \"{url}\" }}"),
        Dependency::Path(p) => {
            format!("dynamic-motion = {{ path = \"{}\" }}", p.replace('\\', "/"))
        }
    };
    let cargo = format!(
        r#"[package]
name = "{crate_name}"
version = "0.1.0"
edition = "2024"

[dependencies]
{dep_line}
serde = {{ version = "1", features = ["derive"] }}

[profile.dev]
opt-level = 1

[profile.dev.package."*"]
opt-level = 3

[profile.release]
lto = "thin"
"#
    );
    let readme = format!(
        "# {name}\n\nA video made with [Dynamic Motion]({REPO_URL}).\n\n```sh\ncargo run --release                      # live preview\ncargo run --release -- list              # compositions\ncargo run --release -- render Intro      # out/Intro.mp4\ncargo run --release -- still Intro --frame 60\n```\n"
    );
    std::fs::create_dir_all(dir.join("src"))
        .with_context(|| format!("cannot create {}", dir.display()))?;
    std::fs::write(dir.join("Cargo.toml"), cargo)?;
    std::fs::write(
        dir.join("src/main.rs"),
        MAIN_RS.replace("__NAME__", &title_case(name)),
    )?;
    std::fs::write(dir.join(".gitignore"), GITIGNORE)?;
    std::fs::write(dir.join("README.md"), readme)?;
    Ok(())
}

fn title_case(s: &str) -> String {
    s.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_project_is_valid() {
        let p = crate::project::Project::from_json(SAMPLE_PROJECT).unwrap();
        let r = p.into_composition().resolve(None).unwrap();
        assert_eq!(r.meta.duration, 150);
        for f in [0.0, 20.0, 75.0, 149.0] {
            let _ = r.node_at(f);
        }
    }

    #[test]
    fn titles() {
        assert_eq!(title_case("my-cool_video"), "My Cool Video");
    }
}
