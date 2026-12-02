//! End to end: a React project evaluated by Node.js becomes ordinary compositions.
//! Skipped when Node.js or the built SDK (`packages/react/dist`) is missing.

use dm_js::{Bridge, BridgeOptions};
use dm_scene::{Content, Node};
use std::path::{Path, PathBuf};

fn sdk_server() -> Option<PathBuf> {
    let server = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packages/react/dist/server.js")
        .canonicalize()
        .ok()?;
    let node = std::process::Command::new("node")
        .arg("--version")
        .output()
        .ok()?;
    node.status.success().then_some(server)
}

/// A scratch project directory with one entry file.
fn project(name: &str, source: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dm-js-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("index.tsx");
    std::fs::write(&entry, source).unwrap();
    entry
}

fn options(entry: &Path, server: &Path) -> BridgeOptions {
    let mut o = BridgeOptions::new(entry);
    o.server = Some(server.to_path_buf());
    o
}

fn texts(node: &Node, out: &mut Vec<String>) {
    match &node.content {
        Content::Text(t) => out.push(t.text.clone()),
        Content::Group(children) => children.iter().for_each(|c| texts(c, out)),
        _ => {}
    }
}

const PROJECT: &str = r##"
import { Audio, Background, Composition, Sequence, Text, loadGoogleFont, registerRoot,
         useCurrentFrame, useVideoConfig } from 'dynamic-motion';

loadGoogleFont('Inter', { weights: [400, 700] });

function Title({ title, loud }: { title: string; loud: boolean }) {
  const frame = useCurrentFrame();
  const { width, height, durationInFrames } = useVideoConfig();
  if (title === 'explode' && frame >= 5) throw new Error('kaboom at frame ' + frame);
  return (
    <>
      <Background fill="#102030" />
      <Text x={width / 2} y={height / 2} fontSize={40 + frame}>{`${title} ${frame}/${durationInFrames}`}</Text>
      <Sequence from={10}>
        <Audio src="music.mp3" volume={(f) => (loud ? 1 : f / 10)} />
      </Sequence>
    </>
  );
}

registerRoot(() => (
  <>
    <Composition id="Title" component={Title} width={640} height={360} fps={30} durationInFrames={60}
      defaultProps={{ title: 'Hello', loud: false }} backgroundColor="#102030"
      calculateMetadata={({ props }) => ({ durationInFrames: props.title.length * 10 })} />
    <Composition id="Other" component={Title} width={100} height={100} fps={24} durationInFrames={24}
      defaultProps={{ title: 'x', loud: true }} />
  </>
));
"##;

#[test]
fn react_projects_become_compositions() {
    let Some(server) = sdk_server() else {
        eprintln!("skipping: Node.js or packages/react/dist not available");
        return;
    };
    let entry = project("basic", PROJECT);
    let bridge = Bridge::start(options(&entry, &server)).expect("bridge starts");
    let comps = bridge.compositions().expect("compositions");
    assert_eq!(
        comps.iter().map(|c| c.id()).collect::<Vec<_>>(),
        ["Title", "Other"]
    );
    let title = &comps[0];
    assert_eq!(
        (title.meta.width, title.meta.height, title.meta.fps),
        (640, 360, 30.0)
    );
    assert_eq!(title.meta.background, dm_core::Color::hex("#102030"));
    assert_eq!(title.google_fonts[0].family, "Inter");
    assert_eq!(title.google_fonts[0].weights, [400, 700]);

    // Default props: calculateMetadata makes the video 10 frames per letter long.
    let resolved = title.resolve(None).expect("resolve");
    assert_eq!(resolved.meta.duration, 50);
    let mut found = Vec::new();
    texts(&resolved.node_at(7.0), &mut found);
    assert_eq!(found, ["Hello 7/50"]);

    // Input props override defaults and reach both metadata and the component.
    let custom = title
        .resolve(Some(&serde_json::json!({ "title": "Hi" })))
        .expect("resolve with props");
    assert_eq!(custom.meta.duration, 20);
    found.clear();
    texts(&custom.node_at(3.5), &mut found);
    assert_eq!(
        found,
        ["Hi 3.5/20"],
        "fractional frames reach the component"
    );

    // Sounds in the tree are part of the scene, with per-frame volume.
    let mut sounds = Vec::new();
    dm_scene::collect_audio(&resolved.node_at(15.0), &mut sounds);
    assert_eq!(sounds.len(), 1);
    assert!((sounds[0].time - 5.0 / 30.0).abs() < 1e-9);
    assert!((sounds[0].volume - 0.5).abs() < 1e-9);

    // Frames can be evaluated from many threads at once.
    std::thread::scope(|s| {
        for t in 0..4 {
            let resolved = &resolved;
            s.spawn(move || {
                for f in 0..20 {
                    let frame = (t * 20 + f) % 50;
                    let mut found = Vec::new();
                    texts(&resolved.node_at(frame as f64), &mut found);
                    assert_eq!(found, [format!("Hello {frame}/50")]);
                }
            });
        }
    });
    assert_eq!(bridge.take_error(), None);

    // A component that throws produces an error card and is reported.
    let broken = title
        .resolve(Some(&serde_json::json!({ "title": "explode" })))
        .expect("resolve");
    assert!(!broken.node_at(2.0).is_empty());
    assert_eq!(bridge.take_error(), None);
    found.clear();
    texts(&broken.node_at(9.0), &mut found);
    assert_eq!(found[0], "Error");
    let error = bridge.take_error().expect("the failure is recorded");
    assert!(error.contains("kaboom at frame 9"), "{error}");
    // The worker recovers for the next frame.
    found.clear();
    texts(&broken.node_at(1.0), &mut found);
    assert_eq!(found, ["explode 1/70"]);
}

#[test]
fn build_errors_and_missing_roots_are_explained() {
    let Some(server) = sdk_server() else {
        return;
    };
    let entry = project("syntax", "export const x = <div>;\n");
    let err = Bridge::start(options(&entry, &server))
        .err()
        .expect("must fail");
    assert!(format!("{err:#}").contains("index.tsx"), "{err:#}");

    let entry = project("noroot", "export const x = 1;\n");
    let err = Bridge::start(options(&entry, &server))
        .err()
        .expect("must fail");
    assert!(format!("{err:#}").contains("registerRoot"), "{err:#}");
}

#[test]
fn watch_mode_reloads_changed_sources() {
    let Some(server) = sdk_server() else {
        return;
    };
    let source = |label: &str, frames: u32| {
        format!(
            "import {{ Composition, Text, registerRoot }} from 'dynamic-motion';\n\
             const Scene = () => <Text>{label}</Text>;\n\
             registerRoot(() => <Composition id=\"Live\" component={{Scene}} width={{320}} \
             height={{180}} fps={{30}} durationInFrames={{{frames}}} />);\n"
        )
    };
    let entry = project("watch", &source("before", 30));
    let mut opts = options(&entry, &server);
    opts.watch = true;
    let bridge = Bridge::start(opts).expect("bridge starts");
    let first = bridge
        .compositions()
        .unwrap()
        .remove(0)
        .resolve(None)
        .unwrap();
    let mut found = Vec::new();
    texts(&first.node_at(0.0), &mut found);
    assert_eq!(found, ["before"]);
    assert!(bridge.poll_reload().is_none(), "nothing changed yet");

    let wait = |what: &str| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            if let Some(r) = bridge.poll_reload() {
                return r;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no reload after {what}"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };

    // An edit is picked up: new metadata and new output.
    std::fs::write(&entry, source("after", 45)).unwrap();
    let comps = wait("the edit").expect("reload succeeds");
    let next = comps[0].resolve(None).unwrap();
    assert_eq!(next.meta.duration, 45);
    found.clear();
    texts(&next.node_at(0.0), &mut found);
    assert_eq!(found, ["after"]);

    // A broken edit is reported, and fixing it recovers.
    std::fs::write(&entry, "const broken = <;\n").unwrap();
    let err = wait("the broken edit").expect_err("build error");
    assert!(format!("{err:#}").contains("index.tsx"), "{err:#}");
    std::fs::write(&entry, source("fixed", 10)).unwrap();
    let comps = wait("the fix").expect("reload succeeds again");
    assert_eq!(comps[0].resolve(None).unwrap().meta.duration, 10);
}

#[test]
fn the_checkout_sdk_is_found_when_it_is_built() {
    let built = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packages/react/dist/server.js")
        .is_file();
    // Holds wherever the program ends up, as long as the checkout it came from is there.
    assert_eq!(dm_js::sdk_dir().is_some(), built);
}
