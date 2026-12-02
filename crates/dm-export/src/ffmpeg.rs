//! FFmpeg process management.

use anyhow::{Context, Result, bail};
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::JoinHandle;

pub fn ffmpeg_bin() -> String {
    std::env::var("DMOTION_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

/// True if an `ffmpeg` binary can be executed.
pub fn ffmpeg_available() -> bool {
    Command::new(ffmpeg_bin())
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Frame rate as an FFmpeg argument, using exact rationals for NTSC rates.
pub fn fps_arg(fps: f64) -> String {
    for base in [24.0, 30.0, 48.0, 60.0, 120.0] {
        let ntsc = base * 1000.0 / 1001.0;
        if (fps - ntsc).abs() < 0.005 {
            return format!("{}/1001", (base * 1000.0) as u64);
        }
    }
    if (fps - fps.round()).abs() < 1e-9 {
        format!("{}", fps.round() as u64)
    } else {
        format!("{fps:.6}")
    }
}

/// A running FFmpeg encoder that accepts raw frames on stdin.
pub struct FfmpegSink {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr: Option<JoinHandle<String>>,
}

impl FfmpegSink {
    pub fn spawn(args: &[String]) -> Result<Self> {
        let mut child = Command::new(ffmpeg_bin())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("cannot start ffmpeg - install FFmpeg and make sure it is on PATH (or set DMOTION_FFMPEG)")?;
        let stdin = child.stdin.take();
        let mut err = child.stderr.take().expect("piped stderr");
        let stderr = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = err.read_to_string(&mut s);
            s
        });
        Ok(FfmpegSink {
            child,
            stdin,
            stderr: Some(stderr),
        })
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            bail!("ffmpeg input already closed");
        };
        if stdin.write_all(bytes).is_err() {
            self.stdin = None;
            let log = self.collect_log();
            bail!("ffmpeg stopped accepting frames:\n{}", tail(&log));
        }
        Ok(())
    }

    fn collect_log(&mut self) -> String {
        let _ = self.child.wait();
        self.stderr
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default()
    }

    /// Close stdin and wait for the encoder to finish.
    pub fn finish(mut self) -> Result<()> {
        drop(self.stdin.take());
        let status = self.child.wait()?;
        let log = self
            .stderr
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        if !status.success() {
            bail!("ffmpeg failed ({status}):\n{}", tail(&log));
        }
        Ok(())
    }

    /// Abort the encoder.
    pub fn kill(mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().collect();
    let start = lines.len().saturating_sub(15);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_args() {
        assert_eq!(fps_arg(30.0), "30");
        assert_eq!(fps_arg(29.97), "30000/1001");
        assert_eq!(fps_arg(23.976), "24000/1001");
        assert_eq!(fps_arg(12.5), "12.500000");
    }
}
