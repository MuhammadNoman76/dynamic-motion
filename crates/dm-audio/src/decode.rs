//! Decoding through FFmpeg.

use crate::SAMPLE_RATE;
use anyhow::{Context, Result, bail};
use dm_assets::{ffmpeg_bin, ffprobe_bin};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// What ffprobe knows about the audio in a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceInfo {
    /// Container duration in seconds (`0` when unknown).
    pub duration: f64,
}

/// Probe a media file. `Ok(None)` means the file has no audio stream.
pub fn probe(path: &Path) -> Result<Option<SourceInfo>> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-select_streams", "a:0"])
        .args(["-show_entries", "stream=codec_type:format=duration"])
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .context("cannot run ffprobe (is FFmpeg installed and on PATH?)")?;
    if !out.status.success() {
        bail!(
            "ffprobe failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut has_audio = false;
    let mut duration = 0.0;
    for line in text.lines() {
        match line.trim().split_once('=') {
            Some(("codec_type", "audio")) => has_audio = true,
            Some(("duration", v)) => duration = v.parse().unwrap_or(0.0),
            _ => {}
        }
    }
    Ok(has_audio.then_some(SourceInfo { duration }))
}

/// `atempo` only accepts 0.5 to 2.0 in older FFmpeg builds, so chain steps.
fn atempo_chain(mut rate: f64) -> Option<String> {
    if (rate - 1.0).abs() < 1e-4 {
        return None;
    }
    let mut steps = Vec::new();
    while rate > 2.0 {
        steps.push("atempo=2.0".to_string());
        rate /= 2.0;
    }
    while rate < 0.5 {
        steps.push("atempo=0.5".to_string());
        rate /= 0.5;
    }
    steps.push(format!("atempo={rate:.6}"));
    Some(steps.join(","))
}

/// Decode part of a file to 48 kHz float samples and hand them to `sink` in chunks.
///
/// `start` is the position in the source in seconds, `length` the amount of *output* to
/// produce in seconds (`None` = to the end), `rate` the playback speed (pitch is
/// preserved). Returning `false` from `sink` stops decoding early.
pub fn decode(
    path: &Path,
    start: f64,
    length: Option<f64>,
    rate: f64,
    channels: usize,
    mut sink: impl FnMut(&[f32]) -> bool,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg_bin());
    cmd.args(["-v", "error", "-nostdin"]);
    if start > 0.0 {
        cmd.args(["-ss", &format!("{start:.6}")]);
    }
    cmd.arg("-i").arg(path).args(["-vn", "-sn", "-dn"]);
    if let Some(chain) = atempo_chain(rate) {
        cmd.args(["-af", &chain]);
    }
    if let Some(len) = length {
        cmd.args(["-t", &format!("{:.6}", len.max(0.0))]);
    }
    cmd.args(["-f", "f32le", "-acodec", "pcm_f32le"])
        .args(["-ac", &channels.to_string()])
        .args(["-ar", &SAMPLE_RATE.to_string()])
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .context("cannot run ffmpeg (is FFmpeg installed and on PATH?)")?;
    let mut stdout = child.stdout.take().expect("piped stdout");

    let mut bytes = vec![0u8; 1 << 16];
    let mut samples: Vec<f32> = Vec::with_capacity(1 << 14);
    let mut carry = 0usize;
    let mut stopped = false;
    loop {
        let n = match stdout.read(&mut bytes[carry..]) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e).context("cannot read from ffmpeg");
            }
        };
        let have = carry + n;
        let whole = have / 4 * 4;
        samples.clear();
        samples.extend(
            bytes[..whole]
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        );
        bytes.copy_within(whole..have, 0);
        carry = have - whole;
        if !sink(&samples) {
            stopped = true;
            break;
        }
    }
    drop(stdout);
    if stopped {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(());
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!(
            "ffmpeg could not decode {}: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tempo_chains_stay_in_range() {
        assert_eq!(atempo_chain(1.0), None);
        assert_eq!(atempo_chain(1.5).as_deref(), Some("atempo=1.500000"));
        assert_eq!(
            atempo_chain(4.0).as_deref(),
            Some("atempo=2.0,atempo=2.000000")
        );
        assert_eq!(
            atempo_chain(0.25).as_deref(),
            Some("atempo=0.5,atempo=0.500000")
        );
    }
}
