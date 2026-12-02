use dm_export::{Codec, ExportOptions, export, ffmpeg_available, render_still};
use dm_render::{RenderOptions, Renderer};
use dm_scene::prelude::*;

fn comp() -> Composition {
    Composition::new("t", 64, 36, 30.0, 12, |ctx| {
        group([
            ctx.background(Color::hex("#101820")),
            rect(10.0, 10.0)
                .fill(Color::RED)
                .at(5.0 + ctx.frame * 4.0, 18.0),
        ])
    })
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("dm-export-test-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

#[test]
fn png_sequence() {
    let r = Renderer::new(RenderOptions::default());
    let c = comp().resolve(None).unwrap();
    let out = tmp("seq.png");
    let mut seen = 0;
    let stats = export(
        &r,
        &c,
        &ExportOptions {
            codec: Some(Codec::Png),
            concurrency: 3,
            ..ExportOptions::new(&out)
        },
        |p| seen = p.done,
    )
    .unwrap();
    assert_eq!(stats.frames, 12);
    assert_eq!(seen, 12);
    assert!(stats.output.join("frame-00011.png").exists());
}

#[test]
fn still_png() {
    let r = Renderer::new(RenderOptions::default());
    let c = comp().resolve(None).unwrap();
    let out = tmp("still.png");
    render_still(&r, &c, 3.0, &out).unwrap();
    assert!(std::fs::metadata(&out).unwrap().len() > 50);
}

#[test]
fn encodes_with_ffmpeg() {
    if !ffmpeg_available() {
        eprintln!("ffmpeg not found; skipping");
        return;
    }
    let r = Renderer::new(RenderOptions::default());
    let c = comp().resolve(None).unwrap();
    for (name, codec) in [
        ("a.mp4", Codec::H264),
        ("b.webm", Codec::Vp9),
        ("c.gif", Codec::Gif),
        ("d.mov", Codec::ProRes),
    ] {
        let out = tmp(name);
        let stats = export(
            &r,
            &c,
            &ExportOptions {
                codec: Some(codec),
                ..ExportOptions::new(&out)
            },
            |_| {},
        )
        .unwrap_or_else(|e| panic!("{codec}: {e:#}"));
        assert_eq!(stats.frames, 12);
        let len = std::fs::metadata(&out).unwrap().len();
        assert!(len > 200, "{codec}: {len} bytes");
    }
}

#[test]
fn partial_range() {
    let r = Renderer::new(RenderOptions::default());
    let c = comp().resolve(None).unwrap();
    let out = tmp("range");
    let stats = export(
        &r,
        &c,
        &ExportOptions {
            codec: Some(Codec::Png),
            frames: Some((4, 6)),
            ..ExportOptions::new(&out)
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(stats.frames, 3);
    assert!(out.join("frame-00004.png").exists());
    assert!(!out.join("frame-00003.png").exists());
}

#[test]
fn video_clip_and_audio_mix() {
    if !ffmpeg_available() {
        eprintln!("ffmpeg not found; skipping");
        return;
    }
    let dir = tmp("media");
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("clip.mp4");
    let tone = dir.join("tone.wav");
    let run = |args: &[&str]| {
        let ok = std::process::Command::new("ffmpeg")
            .args(["-y", "-v", "error"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "ffmpeg {args:?}");
    };
    // Solid red 2 second clip and a 1 second tone.
    run(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=red:s=64x36:r=30:d=2",
        "-pix_fmt",
        "yuv420p",
        clip.to_str().unwrap(),
    ]);
    run(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=1",
        tone.to_str().unwrap(),
    ]);

    let clip2 = clip.clone();
    let comp = Composition::new("v", 64, 36, 30.0, 30, move |ctx| {
        group([
            ctx.background(Color::BLACK),
            ctx.video(clip2.clone()).size(64.0, 36.0).pos(ctx.center()),
        ])
    })
    .audio(
        AudioTrack::new(&tone)
            .at(5.0)
            .volume(0.5)
            .fade_in(5.0)
            .fade_out(5.0),
    )
    .resolve(None)
    .unwrap();
    let r = Renderer::new(RenderOptions::default());

    let frame = r.render(&comp, 10.0);
    let px = frame.pixel(32, 18).unwrap().demultiply();
    assert!(
        px.red() > 200 && px.green() < 60,
        "video frame not drawn: {px:?}"
    );

    let out = tmp("with-audio.mp4");
    export(&r, &comp, &ExportOptions::new(&out), |_| {}).unwrap();
    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
        ])
        .arg(&out)
        .output()
        .unwrap();
    let streams = String::from_utf8_lossy(&probe.stdout);
    assert!(
        streams.contains("video") && streams.contains("audio"),
        "{streams}"
    );
}
