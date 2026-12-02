//! `dmotion transcribe`: speech to captions with whisper.cpp, without any setup. The
//! program and the model are downloaded on first use and cached.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const USAGE: &str = "\
usage: dmotion transcribe <audio or video file> [options]

    -o, --output FILE     captions as JSON (default: <input>.captions.json)
        --srt FILE        also write SubRip subtitles
        --model NAME      tiny, base, small, medium, large-v3, large-v3-turbo, with .en for
                          English-only variants, or a path to a ggml model (default: base)
        --language CODE   spoken language, e.g. en, ur, ar (default: auto-detect)
        --lines           one caption per phrase instead of one per word

The JSON is what <Captions captions={...}> takes:
    import captions from './talk.captions.json';
";

/// A caption in the format the React SDK reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Caption {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

struct Options {
    input: PathBuf,
    output: PathBuf,
    srt: Option<PathBuf>,
    model: String,
    language: String,
    lines: bool,
}

fn parse(args: &[String]) -> Result<Options> {
    let mut input = None;
    let mut output = None;
    let mut srt = None;
    let mut model = "base".to_string();
    let mut language = "auto".to_string();
    let mut lines = false;
    let mut i = 0;
    let value = |i: &mut usize, flag: &str| -> Result<String> {
        *i += 1;
        args.get(*i)
            .cloned()
            .with_context(|| format!("{flag} needs a value"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => output = Some(PathBuf::from(value(&mut i, "--output")?)),
            "--srt" => srt = Some(PathBuf::from(value(&mut i, "--srt")?)),
            "--model" => model = value(&mut i, "--model")?,
            "--language" | "-l" => language = value(&mut i, "--language")?,
            "--lines" => lines = true,
            "-h" | "--help" => bail!("{USAGE}"),
            a if !a.starts_with('-') && input.is_none() => input = Some(PathBuf::from(a)),
            a => bail!("unexpected argument {a:?}\n\n{USAGE}"),
        }
        i += 1;
    }
    let input = input.with_context(|| USAGE.to_string())?;
    let output = output.unwrap_or_else(|| input.with_extension("captions.json"));
    Ok(Options {
        input,
        output,
        srt,
        model,
        language,
        lines,
    })
}

fn runs(program: &Path) -> bool {
    Command::new(program)
        .arg("--help")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

fn find_file(dir: &Path, names: &[&str], depth: u32) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut folders = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            folders.push(path);
        } else if names
            .iter()
            .any(|n| path.file_name().is_some_and(|f| f.eq_ignore_ascii_case(n)))
        {
            return Some(path);
        }
    }
    if depth == 0 {
        return None;
    }
    folders.iter().find_map(|f| find_file(f, names, depth - 1))
}

/// The whisper.cpp program in a folder it was unpacked to. `whisper-cli` is the current
/// name; older builds call it `main` (newer ones keep a `main` that only prints a notice,
/// so it is the last resort).
fn installed(home: &Path) -> Option<PathBuf> {
    ["whisper-cli.exe", "whisper-cli", "main.exe"]
        .iter()
        .find_map(|name| find_file(home, &[name], 3))
}

/// The download URL of the newest 64-bit Windows build among recent releases. whisper.cpp
/// attaches its builds to separate "build" releases; a version release often has no files.
fn windows_build(releases: &Value) -> Option<String> {
    releases.as_array()?.iter().find_map(|release| {
        release["assets"]
            .as_array()?
            .iter()
            .find(|a| a["name"] == "whisper-bin-x64.zip")?["browser_download_url"]
            .as_str()
            .map(str::to_string)
    })
}

/// Unpack a zip archive with what Windows ships: bsdtar, or PowerShell as a fallback.
fn unzip(zip: &Path, to: &Path) -> Result<()> {
    let tar = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("tar.exe"))
        .filter(|tar| tar.is_file());
    if let Some(tar) = tar {
        let done = Command::new(tar)
            .arg("-xf")
            .arg(zip)
            .arg("-C")
            .arg(to)
            .stdin(Stdio::null())
            .status();
        if done.is_ok_and(|s| s.success()) {
            return Ok(());
        }
    }
    let quote = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let done = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            quote(zip),
            quote(to)
        ))
        .stdin(Stdio::null())
        .status()
        .context("cannot unpack the whisper.cpp download")?;
    if !done.success() {
        bail!("cannot unpack {}", zip.display());
    }
    Ok(())
}

/// The whisper.cpp command line program: `DMOTION_WHISPER`, one on `PATH`, or (on 64-bit
/// Windows) the official build, downloaded once.
fn whisper() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("DMOTION_WHISPER").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    for name in ["whisper-cli", "whisper-cpp"] {
        if runs(Path::new(name)) {
            return Ok(PathBuf::from(name));
        }
    }
    let home = dm_assets::cache_dir().join("whisper");
    if let Some(found) = installed(&home) {
        return Ok(found);
    }
    if !(cfg!(windows) && cfg!(target_arch = "x86_64")) {
        bail!(
            "whisper.cpp is not installed. Install it (macOS: `brew install whisper-cpp`; Linux: build https://github.com/ggml-org/whisper.cpp) so `whisper-cli` is on PATH, or point DMOTION_WHISPER at the executable."
        );
    }
    eprintln!("Downloading whisper.cpp (once)...");
    let releases = dm_assets::fetch_text(
        "https://api.github.com/repos/ggml-org/whisper.cpp/releases?per_page=30",
    )
    .context("cannot look up the whisper.cpp releases")?;
    let releases: Value =
        serde_json::from_str(&releases).context("unexpected reply from GitHub")?;
    // An error reply (for example a rate limit) is an object with a message.
    if let Some(message) = releases["message"].as_str() {
        bail!("GitHub did not list the whisper.cpp releases: {message}");
    }
    let url = windows_build(&releases).context(
        "no recent whisper.cpp release has a Windows build (whisper-bin-x64.zip). Download whisper.cpp yourself and point DMOTION_WHISPER at whisper-cli.exe.",
    )?;
    let zip = dm_assets::fetch(&url)?;
    std::fs::create_dir_all(&home)?;
    unzip(&zip, &home)?;
    installed(&home).context("the whisper.cpp download did not contain whisper-cli")
}

/// A ggml model: a path, or a name downloaded once from the whisper.cpp model repository.
fn model(name: &str) -> Result<PathBuf> {
    let as_path = Path::new(name);
    if as_path.is_file() {
        return Ok(as_path.to_path_buf());
    }
    if name.contains(['/', '\\']) || name.ends_with(".bin") {
        bail!("model file not found: {name}");
    }
    let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-{name}.bin");
    eprintln!("Preparing the {name} model (downloaded once)...");
    dm_assets::fetch(&url).with_context(|| {
        format!(
            "cannot download the {name:?} model. Known names: tiny, base, small, medium, \
             large-v3, large-v3-turbo (add .en for English-only)"
        )
    })
}

/// Captions from the JSON whisper.cpp writes with `--output-json`.
pub fn captions_from_whisper(transcript: &Value) -> Vec<Caption> {
    transcript["transcription"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let text = item["text"].as_str()?;
            // Whisper marks non-speech with bracketed tags such as [BLANK_AUDIO] or [MUSIC].
            let spoken = text.trim();
            if spoken.is_empty() || (spoken.starts_with('[') && spoken.ends_with(']')) {
                return None;
            }
            Some(Caption {
                text: text.to_string(),
                start_ms: item["offsets"]["from"].as_u64()?,
                end_ms: item["offsets"]["to"].as_u64()?,
            })
        })
        .collect()
}

fn srt_time(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// SubRip text. Words are grouped into lines of up to about 42 characters.
pub fn to_srt(captions: &[Caption]) -> String {
    let mut cues: Vec<Caption> = Vec::new();
    for c in captions {
        let word = c.text.trim();
        match cues.last_mut() {
            Some(last)
                if last.text.len() + 1 + word.len() <= 42
                    && c.start_ms.saturating_sub(last.end_ms) < 700
                    && !last.text.ends_with(['.', '?', '!']) =>
            {
                last.text.push(' ');
                last.text.push_str(word);
                last.end_ms = c.end_ms;
            }
            _ => cues.push(Caption {
                text: word.to_string(),
                ..c.clone()
            }),
        }
    }
    cues.iter()
        .enumerate()
        .map(|(i, c)| {
            format!(
                "{}\n{} --> {}\n{}\n",
                i + 1,
                srt_time(c.start_ms),
                srt_time(c.end_ms),
                c.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn run(args: &[String]) -> Result<()> {
    let opts = parse(args)?;
    if !opts.input.is_file() {
        bail!("no such file: {}", opts.input.display());
    }
    let program = whisper()?;
    let model = model(&opts.model)?;

    // whisper.cpp wants 16 kHz mono PCM.
    let work = std::env::temp_dir().join(format!("dmotion-transcribe-{}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let wav = work.join("audio.wav");
    let converted = Command::new(dm_assets::ffmpeg_bin())
        .args(["-y", "-v", "error", "-i"])
        .arg(&opts.input)
        .args(["-vn", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(&wav)
        .stdin(Stdio::null())
        .status()
        .context("cannot run ffmpeg (is FFmpeg installed and on PATH?)")?;
    if !converted.success() {
        let _ = std::fs::remove_dir_all(&work);
        bail!(
            "ffmpeg could not read the audio of {}",
            opts.input.display()
        );
    }

    eprintln!("Transcribing {}...", opts.input.display());
    let base = work.join("transcript");
    let mut cmd = Command::new(&program);
    cmd.arg("-m")
        .arg(&model)
        .arg("-f")
        .arg(&wav)
        .args(["-l", &opts.language, "--output-json", "--no-prints"])
        .arg("--output-file")
        .arg(&base);
    if !opts.lines {
        // One caption per word, which is what word-by-word highlighting needs.
        cmd.args(["--max-len", "1", "--split-on-word"]);
    }
    let result = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .with_context(|| format!("cannot run {}", program.display()))?;
    let transcript = std::fs::read_to_string(base.with_extension("json"));
    let _ = std::fs::remove_dir_all(&work);
    if !result.status.success() {
        bail!(
            "whisper.cpp failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
    }
    let transcript: Value =
        serde_json::from_str(&transcript.context("whisper.cpp did not write a transcript")?)
            .context("whisper.cpp wrote an unreadable transcript")?;
    let captions = captions_from_whisper(&transcript);

    let list: Vec<Value> = captions
        .iter()
        .map(|c| json!({ "text": c.text, "startMs": c.start_ms, "endMs": c.end_ms }))
        .collect();
    if let Some(dir) = opts.output.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&opts.output, serde_json::to_string_pretty(&list)? + "\n")
        .with_context(|| format!("cannot write {}", opts.output.display()))?;
    if let Some(srt) = &opts.srt {
        std::fs::write(srt, to_srt(&captions))
            .with_context(|| format!("cannot write {}", srt.display()))?;
    }
    let seconds = captions
        .last()
        .map(|c| c.end_ms as f64 / 1000.0)
        .unwrap_or(0.0);
    eprintln!(
        "✓ {} captions covering {seconds:.1}s → {}",
        captions.len(),
        opts.output.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn options_have_sensible_defaults() {
        let o = parse(&args(&["talk.mp4"])).unwrap();
        assert_eq!(o.output, PathBuf::from("talk.captions.json"));
        assert_eq!(
            (o.model.as_str(), o.language.as_str(), o.lines),
            ("base", "auto", false)
        );
        let o = parse(&args(&[
            "a.wav",
            "-o",
            "c.json",
            "--srt",
            "c.srt",
            "--model",
            "small.en",
            "--language",
            "en",
            "--lines",
        ]))
        .unwrap();
        assert_eq!(
            (o.output, o.srt),
            (PathBuf::from("c.json"), Some(PathBuf::from("c.srt")))
        );
        assert_eq!(
            (o.model.as_str(), o.language.as_str(), o.lines),
            ("small.en", "en", true)
        );
        assert!(parse(&args(&[])).is_err());
        assert!(parse(&args(&["a.wav", "--model"])).is_err());
        assert!(parse(&args(&["a.wav", "--wat"])).is_err());
    }

    #[test]
    fn the_windows_build_is_found_on_a_build_release() {
        // The layout GitHub returns today: the version release has no files; the build
        // releases around it do.
        let releases = json!([
            { "tag_name": "v1.9.6", "assets": [] },
            { "tag_name": "b5907", "assets": [
                { "name": "whisper-bin-ubuntu-x64.tar.gz", "browser_download_url": "https://example/u.tar.gz" },
                { "name": "whisper-blas-bin-x64.zip", "browser_download_url": "https://example/blas.zip" },
                { "name": "whisper-bin-x64.zip", "browser_download_url": "https://example/b5907.zip" },
            ]},
            { "tag_name": "b5454", "assets": [
                { "name": "whisper-bin-x64.zip", "browser_download_url": "https://example/b5454.zip" },
            ]},
        ]);
        assert_eq!(
            windows_build(&releases).as_deref(),
            Some("https://example/b5907.zip")
        );
        assert_eq!(
            windows_build(&json!([{ "tag_name": "v2", "assets": [] }])),
            None
        );
        assert_eq!(windows_build(&json!({ "message": "rate limited" })), None);
    }

    #[test]
    fn the_real_program_is_preferred_over_the_old_name() {
        let dir = std::env::temp_dir().join(format!("dm-whisper-test-{}", std::process::id()));
        let release = dir.join("Release");
        std::fs::create_dir_all(&release).unwrap();
        assert_eq!(installed(&dir), None);
        std::fs::write(release.join("main.exe"), b"").unwrap();
        assert_eq!(installed(&dir), Some(release.join("main.exe")));
        std::fs::write(release.join("whisper-cli.exe"), b"").unwrap();
        assert_eq!(installed(&dir), Some(release.join("whisper-cli.exe")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whisper_json_becomes_captions() {
        let transcript = json!({ "transcription": [
            { "offsets": { "from": 0, "to": 400 }, "text": " Hello" },
            { "offsets": { "from": 400, "to": 900 }, "text": " world." },
            { "offsets": { "from": 900, "to": 2000 }, "text": " [BLANK_AUDIO]" },
            { "offsets": { "from": 2000, "to": 2000 }, "text": "" },
            { "offsets": { "from": 2100, "to": 2600 }, "text": " Again" },
        ]});
        let captions = captions_from_whisper(&transcript);
        assert_eq!(
            captions.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            [" Hello", " world.", " Again"]
        );
        assert_eq!((captions[1].start_ms, captions[1].end_ms), (400, 900));
        assert!(captions_from_whisper(&json!({})).is_empty());
    }

    #[test]
    fn srt_groups_words_into_lines() {
        let word = |text: &str, start_ms, end_ms| Caption {
            text: text.into(),
            start_ms,
            end_ms,
        };
        let srt = to_srt(&[
            word(" Hello", 0, 400),
            word(" world.", 400, 900),
            word(" A", 1000, 1200),
            word(" pause", 3_661_000, 3_661_500),
        ]);
        assert_eq!(
            srt,
            "1\n00:00:00,000 --> 00:00:00,900\nHello world.\n\n\
             2\n00:00:01,000 --> 00:00:01,200\nA\n\n\
             3\n01:01:01,000 --> 01:01:01,500\npause\n"
        );
    }
}
