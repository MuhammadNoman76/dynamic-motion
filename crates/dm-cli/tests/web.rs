//! End to end through the `dmotion` binary: React components rendered by a real browser
//! as layers and as whole compositions. Skipped when Node.js, a browser or the built SDK
//! (`packages/react/dist`) is missing.

use std::path::{Path, PathBuf};
use std::process::Command;

const PROJECT: &str = r##"
import { useEffect, useState } from 'react';
import { AbsoluteFill, Composition, Rect, continueRender, delayRender, registerRoot,
         useCurrentFrame, useVideoConfig, webComponent } from '@dynamic-motion/react';

// Rendered with react-dom: real DOM, effects, asynchronous loading.
const Mover = webComponent('Mover', ({ color }: { color: string }) => {
  const frame = useCurrentFrame();
  const { width, height } = useVideoConfig();
  const [loaded, setLoaded] = useState(false);
  const [handle] = useState(() => delayRender('pretend to load data'));
  useEffect(() => {
    const timer = setTimeout(() => {
      setLoaded(true);
      continueRender(handle);
    }, 40);
    return () => clearTimeout(timer);
  }, [handle]);
  if (width !== 200 || height !== 100) throw new Error(`unexpected layer size ${width}x${height}`);
  return (
    <div style={{ position: 'absolute', left: frame * 10, top: 0, width: 20, height: loaded ? 100 : 0, background: color }} />
  );
});

function Layered() {
  return (
    <>
      <Rect x={100} y={150} width={200} height={100} fill="#0000ff" />
      <Mover color="#ff0000" layer={{ width: 200, height: 100, x: 100, y: 50 }} />
    </>
  );
}

function Whole() {
  const frame = useCurrentFrame();
  return <AbsoluteFill style={{ background: frame < 5 ? '#00ff00' : '#ff00ff' }} />;
}

const Broken = webComponent('Broken', () => {
  throw new Error('web kaboom');
});

registerRoot(() => (
  <>
    <Composition id="Layered" component={Layered} width={200} height={200} fps={30} durationInFrames={30} />
    <Composition id="Whole" component={Whole} renderer="browser" width={64} height={36} fps={30} durationInFrames={30} />
    <Composition id="Bad" component={() => <Broken />} width={64} height={36} fps={30} durationInFrames={5} />
  </>
));
"##;

fn prerequisites() -> bool {
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/react/dist/server.js");
    let node = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    sdk.is_file() && node && dm_html::find_browser().is_some()
}

fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dm-cli-web-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.tsx"), PROJECT).unwrap();
    dir
}

/// Render one frame and return the picture, or the error output.
fn still(dir: &Path, id: &str, frame: u32) -> Result<image::RgbaImage, String> {
    let out = dir.join(format!("{id}-{frame}.png"));
    let run = Command::new(env!("CARGO_BIN_EXE_dmotion"))
        .arg("still")
        .arg(dir.join("index.tsx"))
        .args([id, "--frame", &frame.to_string(), "-o"])
        .arg(&out)
        .output()
        .expect("dmotion runs");
    if !run.status.success() {
        return Err(String::from_utf8_lossy(&run.stderr).into_owned());
    }
    Ok(image::open(&out).expect("readable PNG").to_rgba8())
}

fn rgb(img: &image::RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let p = img.get_pixel(x, y).0;
    [p[0], p[1], p[2]]
}

#[test]
fn browser_rendered_components() {
    if !prerequisites() {
        eprintln!("skipping: needs Node.js, a browser and packages/react/dist");
        return;
    }
    let dir = project();

    // A web component as one layer above a native layer. It waited for its data, moves
    // with the frame, and the rest of its layer is transparent.
    let frame5 = still(&dir, "Layered", 5).expect("frame 5");
    assert_eq!(
        rgb(&frame5, 60, 50),
        [255, 0, 0],
        "the web layer at frame 5"
    );
    assert_eq!(rgb(&frame5, 30, 50), [0, 0, 0], "transparent beside it");
    assert_eq!(
        rgb(&frame5, 100, 150),
        [0, 0, 255],
        "the native layer below"
    );
    let frame12 = still(&dir, "Layered", 12).expect("frame 12");
    assert_eq!(rgb(&frame12, 130, 50), [255, 0, 0], "moved with the frame");
    assert_eq!(rgb(&frame12, 60, 50), [0, 0, 0]);

    // A whole composition drawn by the browser.
    assert_eq!(
        rgb(&still(&dir, "Whole", 2).expect("frame 2"), 32, 18),
        [0, 255, 0]
    );
    assert_eq!(
        rgb(&still(&dir, "Whole", 10).expect("frame 10"), 32, 18),
        [255, 0, 255]
    );

    // A component that throws in the browser fails the render with its message.
    let error = still(&dir, "Bad", 0).expect_err("must fail");
    assert!(error.contains("web kaboom"), "{error}");
    assert!(!dir.join("Bad-0.png").exists(), "no picture is left behind");

    let _ = std::fs::remove_dir_all(&dir);
}
