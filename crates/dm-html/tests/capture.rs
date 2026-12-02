//! End-to-end captures through a real browser. Skipped when none is installed.

use dm_html::{Capture, Request, capture};

fn request(markup: &str) -> Request<'_> {
    Request {
        markup: Some(markup),
        url: None,
        css: None,
        head: None,
        base_dir: None,
        width: 200,
        height: 100,
        scale: 1.0,
        frame: 0.0,
        fps: 30.0,
        duration: 90.0,
        props: None,
    }
}

fn px(c: &Capture, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * c.width + x) * 4) as usize;
    [c.rgba[i], c.rgba[i + 1], c.rgba[i + 2], c.rgba[i + 3]]
}

/// Horizontal centre of the opaque pixels on row `y`.
fn centre_x(c: &Capture, y: u32) -> f64 {
    let xs: Vec<u32> = (0..c.width).filter(|x| px(c, *x, y)[3] > 200).collect();
    assert!(!xs.is_empty(), "nothing drawn on row {y}");
    xs.iter().sum::<u32>() as f64 / xs.len() as f64
}

#[test]
fn html_layers() {
    if !dm_html::available() {
        eprintln!("skipping: no Chrome, Chromium or Edge installed");
        return;
    }

    // Static markup: transparent background, CSS layout, device scale.
    let mut req = request("<div class='box'></div>");
    req.css = Some(
        ".box{position:absolute;left:50px;top:25px;width:100px;height:50px;background:#ff0000}",
    );
    // The browser starts on first use. Start it from a thread that ends right away: it has
    // to outlive that thread (Linux can tie a child process to the thread that started it).
    let c = std::thread::scope(|s| {
        s.spawn(|| capture(&req).expect("capture"))
            .join()
            .expect("capture thread")
    });
    assert_eq!((c.width, c.height), (200, 100));
    assert_eq!(px(&c, 100, 50), [255, 0, 0, 255]);
    assert_eq!(px(&c, 10, 10)[3], 0, "the page background is transparent");
    assert!(!c.animated, "plain markup is static");

    req.scale = 2.0;
    let c = capture(&req).expect("capture at 2x");
    assert_eq!((c.width, c.height), (400, 200));
    assert_eq!(px(&c, 200, 100), [255, 0, 0, 255]);

    // A CSS animation is scrubbed by the timeline: 1 s linear, 0 to 100 px.
    let mut anim = request("<div class='dot'></div>");
    anim.css = Some(
        "@keyframes slide{from{transform:translateX(0)}to{transform:translateX(100px)}}\
         .dot{position:absolute;left:0;top:40px;width:20px;height:20px;background:#00ff00;\
         animation:slide 1s linear forwards}",
    );
    let at = |frame: f64| {
        let mut r = anim;
        r.frame = frame;
        capture(&r).expect("animated capture")
    };
    let (a, b, c0) = (at(0.0), at(15.0), at(30.0));
    assert!(a.animated);
    assert!((centre_x(&a, 50) - 9.5).abs() < 1.5, "frame 0 at the start");
    assert!((centre_x(&b, 50) - 59.5).abs() < 1.5, "frame 15 half way");
    assert!(
        (centre_x(&c0, 50) - 109.5).abs() < 1.5,
        "frame 30 at the end"
    );
    // Frames can be captured in any order and give the same picture.
    assert!((centre_x(&at(15.0), 50) - 59.5).abs() < 1.5);

    // Scripts see the virtual clock, the frame event and the props.
    let mut script = request(
        "<div id='bar' style='position:absolute;left:0;top:0;height:100px;background:#0000ff'></div>\
         <script>\
           const bar = document.getElementById('bar');\
           addEventListener('dmotion:frame', e => {\
             bar.style.width = (e.detail.frame * dmotion.props.step) + 'px';\
             bar.dataset.now = performance.now();\
           });\
         </script>",
    );
    script.props = Some(r#"{"step": 4}"#);
    script.frame = 25.0;
    let c = capture(&script).expect("scripted capture");
    assert!(c.animated);
    assert_eq!(px(&c, 95, 50), [0, 0, 255, 255]);
    assert_eq!(px(&c, 105, 50)[3], 0);

    // requestAnimationFrame loops advance with the timeline.
    let mut raf = request(
        "<div id='b' style='position:absolute;top:0;height:100px;width:10px;background:#fff'></div>\
         <script>\
           const b = document.getElementById('b');\
           const tick = t => { b.style.left = (t / 10) + 'px'; requestAnimationFrame(tick); };\
           requestAnimationFrame(tick);\
         </script>",
    );
    raf.frame = 30.0; // 1000 ms -> left: 100px
    let c = capture(&raf).expect("raf capture");
    assert!((centre_x(&c, 50) - 104.5).abs() < 1.5);

    // Full HD captures from several threads that come and go, like an export does.
    let mut big = anim;
    big.width = 1920;
    big.height = 1080;
    std::thread::scope(|s| {
        for t in 0..4 {
            s.spawn(move || {
                for f in 0..3 {
                    let mut r = big;
                    r.frame = (t * 3 + f) as f64;
                    let c = capture(&r).expect("parallel capture");
                    assert_eq!((c.width, c.height), (1920, 1080));
                }
            });
        }
    });
    // The browser is still there for the next frame.
    let c = capture(&big).expect("capture after the threads ended");
    assert!((centre_x(&c, 50) - 9.5).abs() < 1.5);

    dm_html::shutdown();
}
