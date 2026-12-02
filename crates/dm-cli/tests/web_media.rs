//! Browser-rendered components can use the native node vocabulary, and the sound and
//! video inside them end up in the export. Skipped when Node.js, a browser, FFmpeg or the
//! built SDK is missing.

use std::path::{Path, PathBuf};
use std::process::Command;

const PROJECT: &str = r##"
import { AbsoluteFill, Audio, Circle, Composition, Group, Rect, Sequence, Text, Video,
         registerRoot, useCurrentFrame, webComponent } from 'dynamic-motion';

// Native nodes inside a component the browser renders: same props, same coordinates.
const Shapes = webComponent('Shapes', () => {
  const frame = useCurrentFrame();
  return (
    <>
      <Rect x={50} y={50} width={60} height={40} fill="#00ff00" />
      <Circle x={150} y={50} radius={20} fill="#0000ff" />
      <Group x={100} y={150} rotation={90}>
        <Rect x={frame} width={80} height={20} fill="#ff0000" />
      </Group>
      <Rect x={20} y={180} width={40} height={40} anchor="bottom-left" fill="#ffff00" />
      <Text x={100} y={100} fontSize={10} fill="#ffffff">ok</Text>
    </>
  );
});

// Sound and video declared inside a composition the browser renders.
function Media({ tone, clip }: { tone: string; clip: string }) {
  return (
    <AbsoluteFill style={{ background: '#000' }}>
      <Video src={clip} x={32} y={18} width={64} height={36} muted />
      <Sequence from={15}>
        <Audio src={tone} volume={(f) => (f < 15 ? 1 : 0)} />
      </Sequence>
    </AbsoluteFill>
  );
}

registerRoot(() => (
  <>
    <Composition id="Shapes" component={() => <Shapes />} width={200} height={200} fps={30} durationInFrames={30} />
    <Composition id="Media" component={Media} renderer="browser" width={64} height={36} fps={30} durationInFrames={60}
      defaultProps={{ tone: '', clip: '' }} />
  </>
));
"##;

fn has(tool: &str) -> bool {
    Command::new(tool)
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn prerequisites() -> bool {
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/react/dist/server.js");
    let node = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    sdk.is_file() && node && dm_html::find_browser().is_some() && has("ffmpeg") && has("ffprobe")
}

fn ffmpeg(args: &[&str]) {
    let ok = Command::new("ffmpeg")
        .args(["-y", "-v", "error"])
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "ffmpeg {args:?}");
}

fn dmotion(args: &[&str], dir: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_dmotion"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("dmotion runs")
}

fn rgb(img: &image::RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let p = img.get_pixel(x, y).0;
    [p[0], p[1], p[2]]
}

/// Loudness (RMS) of `[from, to]` seconds of a file's soundtrack.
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

#[test]
fn native_nodes_sound_and_video_inside_browser_components() {
    if !prerequisites() {
        eprintln!("skipping: needs Node.js, a browser, FFmpeg and packages/react/dist");
        return;
    }
    let dir: PathBuf =
        std::env::temp_dir().join(format!("dm-cli-web-media-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.tsx"), PROJECT).unwrap();

    // Native nodes drawn by the browser land where the native renderer puts them.
    let out = dmotion(
        &[
            "still",
            "index.tsx",
            "Shapes",
            "--frame",
            "10",
            "-o",
            "shapes.png",
        ],
        &dir,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let img = image::open(dir.join("shapes.png")).unwrap().to_rgba8();
    assert_eq!(
        rgb(&img, 50, 50),
        [0, 255, 0],
        "rectangle centred on its position"
    );
    assert_eq!(rgb(&img, 85, 50), [0, 0, 0], "and no wider than asked");
    assert_eq!(rgb(&img, 150, 50), [0, 0, 255], "circle");
    // The group is rotated 90 degrees: its child's x axis points down the screen.
    assert_eq!(rgb(&img, 100, 160), [255, 0, 0], "child of a rotated group");
    assert_eq!(rgb(&img, 100, 195), [255, 0, 0]);
    assert_eq!(rgb(&img, 130, 160), [0, 0, 0]);
    assert_eq!(
        rgb(&img, 40, 160),
        [255, 255, 0],
        "anchored at its bottom-left corner"
    );
    assert_eq!(rgb(&img, 40, 185), [0, 0, 0]);

    // A tone and a red clip, used from inside a composition the browser renders.
    let tone = dir.join("tone.wav");
    let clip = dir.join("clip.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=3",
        tone.to_str().unwrap(),
    ]);
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=red:s=64x36:r=30:d=3",
        "-pix_fmt",
        "yuv420p",
        clip.to_str().unwrap(),
    ]);
    let props = serde_json::json!({ "tone": tone, "clip": clip }).to_string();
    let out = dmotion(
        &[
            "render",
            "index.tsx",
            "Media",
            "-o",
            "media.mp4",
            "--quiet",
            "--props",
            &props,
        ],
        &dir,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let video = dir.join("media.mp4");

    // The <Audio> starts at frame 15 and its volume function silences it 15 frames later.
    assert!(
        loudness(&video, 0.05, 0.4).expect("has a soundtrack") < 0.01,
        "silent before"
    );
    assert!(loudness(&video, 0.6, 0.9).unwrap() > 0.05, "the tone plays");
    assert!(
        loudness(&video, 1.2, 1.9).unwrap() < 0.01,
        "silenced by its volume function"
    );

    // The <Video> element shows the clip.
    ffmpeg(&[
        "-i",
        video.to_str().unwrap(),
        "-vf",
        "select=eq(n\\,30)",
        "-frames:v",
        "1",
        dir.join("frame.png").to_str().unwrap(),
    ]);
    let frame = image::open(dir.join("frame.png")).unwrap().to_rgba8();
    let [r, g, b] = rgb(&frame, 32, 18);
    assert!(
        r > 200 && g < 60 && b < 60,
        "the clip is drawn: {:?}",
        [r, g, b]
    );

    let _ = std::fs::remove_dir_all(&dir);
}
