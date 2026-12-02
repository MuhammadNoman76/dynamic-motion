//! Audio mixing via FFmpeg filter graphs.

use dm_scene::AudioTrack;
use std::path::{Path, PathBuf};

/// Input arguments and filter chains for a set of audio tracks.
pub struct AudioPlan {
    /// Extra `-i` inputs (in order, starting at FFmpeg input index 1).
    pub inputs: Vec<Vec<String>>,
    /// Filter graph fragment producing `[aout]`, if there is any audio.
    pub filter: Option<String>,
}

/// Build the audio part of the FFmpeg command for frames `[range_start, range_end]`.
pub fn plan(
    tracks: &[AudioTrack],
    fps: f64,
    range_start: u32,
    range_end: u32,
    comp_duration: u32,
    asset_root: Option<&Path>,
) -> AudioPlan {
    let mut inputs = Vec::new();
    let mut chains = Vec::new();
    let out_len = (range_end + 1 - range_start) as f64 / fps;
    for t in tracks {
        let src: PathBuf = match asset_root {
            Some(r) if t.src.is_relative() => r.join(&t.src),
            _ => t.src.clone(),
        };
        if !src.exists() {
            eprintln!("warning: audio file not found: {}", src.display());
            continue;
        }
        let rate = if t.playback_rate > 0.0 {
            t.playback_rate
        } else {
            1.0
        };
        // Track window on the composition timeline, in frames.
        let t_start = t.start;
        let t_end = t
            .duration
            .map(|d| t.start + d)
            .unwrap_or(comp_duration as f64)
            .min(comp_duration as f64);
        // Clip to the export range.
        let vis_start = t_start.max(range_start as f64);
        let vis_end = t_end.min(range_end as f64 + 1.0);
        if vis_end <= vis_start {
            continue;
        }
        let skip = (vis_start - t_start) / fps * rate;
        let delay_s = (vis_start - range_start as f64) / fps;
        let dur_s = (vis_end - vis_start) / fps;
        let total_s = (t_end - t_start) / fps;
        let elapsed_s = (vis_start - t_start) / fps;

        let idx = inputs.len() + 1;
        let mut input = Vec::new();
        if t.looped {
            input.extend(["-stream_loop".to_string(), "-1".to_string()]);
        }
        input.push("-i".into());
        input.push(src.to_string_lossy().into_owned());
        inputs.push(input);

        let mut f = format!(
            "[{idx}:a]atrim=start={:.6},asetpts=PTS-STARTPTS",
            t.trim_start.max(0.0) + skip
        );
        for step in atempo_chain(rate) {
            f.push_str(&format!(",atempo={step:.6}"));
        }
        f.push_str(&format!(
            ",atrim=duration={dur_s:.6},volume={:.4}",
            t.volume.max(0.0)
        ));
        let fade_in = t.fade_in / fps;
        if fade_in > 0.0 && elapsed_s < fade_in {
            // When the export range starts mid-fade, finish the remaining part of it.
            f.push_str(&format!(",afade=t=in:st=0:d={:.6}", fade_in - elapsed_s));
        }
        let fade_out = t.fade_out / fps;
        if fade_out > 0.0 {
            let st = total_s - fade_out - elapsed_s;
            f.push_str(&format!(
                ",afade=t=out:st={:.6}:d={fade_out:.6}",
                st.max(0.0)
            ));
        }
        let ms = (delay_s * 1000.0).round() as u64;
        if ms > 0 {
            f.push_str(&format!(",adelay={ms}:all=1"));
        }
        f.push_str(&format!("[a{}]", chains.len()));
        chains.push(f);
    }
    if chains.is_empty() {
        return AudioPlan {
            inputs,
            filter: None,
        };
    }
    let n = chains.len();
    let labels: String = (0..n).map(|i| format!("[a{i}]")).collect();
    let mix = if n == 1 {
        format!("{labels}apad,atrim=duration={out_len:.6}[aout]")
    } else {
        format!(
            "{labels}amix=inputs={n}:normalize=0:dropout_transition=0,apad,atrim=duration={out_len:.6}[aout]"
        )
    };
    let mut filter = chains.join(";");
    filter.push(';');
    filter.push_str(&mix);
    AudioPlan {
        inputs,
        filter: Some(filter),
    }
}

/// `atempo` only accepts 0.5..=2.0 per instance on older FFmpeg builds; chain as needed.
fn atempo_chain(mut rate: f64) -> Vec<f64> {
    let mut out = Vec::new();
    if (rate - 1.0).abs() < 1e-6 {
        return out;
    }
    while rate > 2.0 {
        out.push(2.0);
        rate /= 2.0;
    }
    while rate < 0.5 {
        out.push(0.5);
        rate /= 0.5;
    }
    out.push(rate);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atempo() {
        assert!(atempo_chain(1.0).is_empty());
        assert_eq!(atempo_chain(4.0), vec![2.0, 2.0]);
        assert_eq!(atempo_chain(0.25), vec![0.5, 0.5]);
    }

    #[test]
    fn missing_files_are_skipped() {
        let p = plan(
            &[AudioTrack::new("does/not/exist.mp3")],
            30.0,
            0,
            89,
            90,
            None,
        );
        assert!(p.filter.is_none());
        assert!(p.inputs.is_empty());
    }
}
