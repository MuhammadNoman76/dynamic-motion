//! The soundtrack: video clips bring their own audio, sounds live in the scene, and volume
//! is a function of the frame.

use dm_export::{ExportOptions, export, ffmpeg_available};
use dm_render::{RenderOptions, Renderer};
use dm_scene::prelude::*;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("dm-sound-test-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn ffmpeg(args: &[&str]) {
    let ok = std::process::Command::new("ffmpeg")
        .args(["-y", "-v", "error"])
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "ffmpeg {args:?}");
}

/// A 2 second red clip with a 440 Hz tone on its soundtrack. Created once, however many
/// tests ask for it at the same time.
fn clip_with_sound() -> PathBuf {
    static CLIP: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    CLIP.get_or_init(|| {
        let clip = dir().join("clip-with-sound.mp4");
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x36:r=30:d=2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-pix_fmt",
            "yuv420p",
            "-shortest",
            clip.to_str().unwrap(),
        ]);
        clip
    })
    .clone()
}

fn tone() -> PathBuf {
    static TONE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    TONE.get_or_init(|| {
        let tone = dir().join("tone.wav");
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=660:duration=3",
            tone.to_str().unwrap(),
        ]);
        tone
    })
    .clone()
}

/// Loudness (RMS) of `[from, to]` seconds of a file's soundtrack, or `None` when it has no
/// audio stream.
fn loudness(file: &Path, from: f64, to: f64) -> Option<f64> {
    dm_audio::probe(file).unwrap()?;
    let mut samples = Vec::new();
    dm_audio::decode(file, 0.0, None, 1.0, 1, |chunk| {
        samples.extend_from_slice(chunk);
        true
    })
    .unwrap();
    let sr = dm_audio::SAMPLE_RATE as f64;
    let a = ((from * sr) as usize).min(samples.len());
    let b = ((to * sr) as usize).min(samples.len());
    let window = &samples[a..b];
    if window.is_empty() {
        return Some(0.0);
    }
    Some((window.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / window.len() as f64).sqrt())
}

fn render(comp: Composition, name: &str) -> PathBuf {
    let out = dir().join(name);
    let comp = comp.resolve(None).unwrap();
    let r = Renderer::new(RenderOptions::default());
    export(&r, &comp, &ExportOptions::new(&out), |_| {}).unwrap();
    out
}

#[test]
fn video_clips_bring_their_own_sound() {
    if !ffmpeg_available() {
        eprintln!("ffmpeg not found; skipping");
        return;
    }
    let clip = clip_with_sound();

    // The clip plays during frames 15..45 of a 60 frame video.
    let c = clip.clone();
    let out = render(
        Composition::new("clip", 64, 36, 30.0, 60, move |ctx| {
            ctx.sequence(15.0, 30.0, |ctx| {
                ctx.video(c.clone()).size(64.0, 36.0).pos(ctx.center())
            })
        }),
        "clip-sound.mp4",
    );
    assert!(
        loudness(&out, 0.05, 0.4).unwrap() < 0.01,
        "silent before the clip"
    );
    assert!(
        loudness(&out, 0.7, 1.3).unwrap() > 0.05,
        "the clip's tone is audible"
    );
    assert!(
        loudness(&out, 1.65, 1.95).unwrap() < 0.01,
        "silent after the clip"
    );

    // Muted clips leave no soundtrack at all.
    let c = clip.clone();
    let out = render(
        Composition::new("muted", 64, 36, 30.0, 30, move |ctx| {
            ctx.video(c.clone())
                .muted()
                .size(64.0, 36.0)
                .pos(ctx.center())
        }),
        "clip-muted.mp4",
    );
    assert_eq!(loudness(&out, 0.0, 1.0), None);
}

#[test]
fn volume_is_a_function_of_the_frame() {
    if !ffmpeg_available() {
        eprintln!("ffmpeg not found; skipping");
        return;
    }
    let tone = tone();

    // Full volume for one second, a half-second fade to silence, then silence.
    let t = tone.clone();
    let out = render(
        Composition::new("duck", 64, 36, 30.0, 75, move |ctx| {
            group([
                ctx.background(Color::BLACK),
                ctx.audio(t.clone())
                    .volume(ctx.interpolate(&[30.0, 45.0], &[1.0, 0.0])),
            ])
        }),
        "per-frame-volume.mp4",
    );
    let loud = loudness(&out, 0.2, 0.9).unwrap();
    let mid = loudness(&out, 1.2, 1.3).unwrap();
    let quiet = loudness(&out, 1.7, 2.4).unwrap();
    assert!(loud > 0.05, "audible at full volume ({loud})");
    assert!(
        mid > loud * 0.25 && mid < loud * 0.75,
        "half way through the fade ({mid} vs {loud})"
    );
    assert!(quiet < loud * 0.02, "silent after the fade ({quiet})");

    // The same automation as keyframes on a composition-level track.
    let duck = Track::new(1.0).key(30.0, 1.0).key(45.0, 0.0);
    let out = render(
        Composition::new("track", 64, 36, 30.0, 75, |ctx| {
            ctx.background(Color::BLACK)
        })
        .audio(AudioTrack::new(&tone).volume(Animated::Keyframes(duck))),
        "keyframed-volume.mp4",
    );
    let (loud2, quiet2) = (
        loudness(&out, 0.2, 0.9).unwrap(),
        loudness(&out, 1.7, 2.4).unwrap(),
    );
    assert!(
        (loud2 - loud).abs() < loud * 0.2,
        "tracks and scene sounds agree"
    );
    assert!(quiet2 < loud2 * 0.02);
}

#[test]
fn partial_ranges_keep_sound_in_sync() {
    if !ffmpeg_available() {
        eprintln!("ffmpeg not found; skipping");
        return;
    }
    let tone = tone();
    // The sound starts at frame 30; exporting frames 15..=44 must put it half a second in.
    let t = tone.clone();
    let comp = Composition::new("range", 64, 36, 30.0, 90, move |ctx| {
        group([
            ctx.background(Color::BLACK),
            ctx.sequence_from(30.0, |ctx| ctx.audio(t.clone())),
        ])
    })
    .resolve(None)
    .unwrap();
    let out = dir().join("range.mp4");
    let r = Renderer::new(RenderOptions::default());
    let mut opts = ExportOptions::new(&out);
    opts.frames = Some((15, 44));
    let stats = export(&r, &comp, &opts, |_| {}).unwrap();
    assert!(stats.has_audio);
    assert!(loudness(&out, 0.05, 0.4).unwrap() < 0.01);
    assert!(loudness(&out, 0.6, 0.95).unwrap() > 0.05);
}
