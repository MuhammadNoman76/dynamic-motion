//! Images, video clips, sound and HTML layers.

use crate::node::{Anchor, Content, Node};
use dm_core::Vec2;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

/// How media fills its box when an exact [`MediaSize`] is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Fit inside the box, preserving aspect ratio (letterbox).
    #[default]
    Contain,
    /// Fill the box, preserving aspect ratio, cropping the overflow.
    Cover,
    /// Stretch to the box.
    Fill,
}

/// The displayed size of an image or video.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum MediaSize {
    /// Natural pixel size.
    #[default]
    Intrinsic,
    Width(f64),
    Height(f64),
    Exact(Vec2),
}

impl MediaSize {
    /// Resolve the box size given the intrinsic media size.
    pub fn resolve(&self, intrinsic: Vec2) -> Vec2 {
        let aspect = if intrinsic.y > 0.0 {
            intrinsic.x / intrinsic.y
        } else {
            1.0
        };
        match *self {
            MediaSize::Intrinsic => intrinsic,
            MediaSize::Width(w) => Vec2::new(w, w / aspect),
            MediaSize::Height(h) => Vec2::new(h * aspect, h),
            MediaSize::Exact(v) => v,
        }
    }
}

/// Raw straight-alpha RGBA8 pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImageSource {
    /// A local path or an `http(s)://` URL (downloaded once and cached).
    File(PathBuf),
    Pixels(Arc<Pixels>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageNode {
    pub source: ImageSource,
    pub size: MediaSize,
    pub fit: Fit,
    pub radius: f64,
}

/// A frame from a video file at a given source time. The clip's own soundtrack is mixed
/// into the export at `volume`.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoNode {
    /// A local path or an `http(s)://` URL (downloaded once and cached).
    pub path: PathBuf,
    /// Time in the source file, in seconds.
    pub time: f64,
    pub size: MediaSize,
    pub fit: Fit,
    pub radius: f64,
    /// Linear gain of the clip's own audio; `0` mutes it.
    pub volume: f64,
    /// Source seconds per timeline second (used to time-stretch the audio).
    pub playback_rate: f64,
}

/// A sound playing at a given source time. Draws nothing; the exporter follows the node
/// through the timeline and mixes what it finds, so sequences, loops and per-frame
/// volume all work the same way as for pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioNode {
    /// A local path or an `http(s)://` URL.
    pub src: PathBuf,
    /// Time in the source file, in seconds.
    pub time: f64,
    /// Linear gain at this frame.
    pub volume: f64,
    /// Source seconds per timeline second.
    pub playback_rate: f64,
}

/// What an HTML layer shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HtmlSource {
    /// Markup. Either a body fragment or a complete document.
    Inline(Arc<str>),
    /// A local `.html` file or a URL.
    Url(PathBuf),
}

/// A web page rendered by a headless browser and composited like any other layer.
///
/// The page sees a virtual clock driven by the timeline: CSS animations and transitions,
/// the Web Animations API, `requestAnimationFrame`, `performance.now()` and `Date.now()`
/// all follow `frame`, so ordinary web animations render frame-accurately. `window.dmotion`
/// holds `{frame, fps, time, durationInFrames, width, height, props}` and a
/// `dmotion:frame` event fires before every capture.
#[derive(Clone, Debug, PartialEq)]
pub struct HtmlNode {
    pub source: HtmlSource,
    /// Extra CSS appended to the document.
    pub css: Option<Arc<str>>,
    /// Extra markup for `<head>` (fonts, stylesheets, scripts).
    pub head: Option<Arc<str>>,
    /// Layout viewport in CSS pixels.
    pub width: f64,
    pub height: f64,
    /// Frame on the page's own timeline.
    pub frame: f64,
    pub fps: f64,
    /// Length of the page's timeline in frames.
    pub duration: f64,
    /// `Some(false)` captures once and reuses the picture for every frame; `Some(true)`
    /// captures every frame; `None` detects animations automatically.
    pub animated: Option<bool>,
    /// JSON exposed to the page as `window.dmotion.props`.
    pub props: Option<Arc<str>>,
    pub radius: f64,
    /// The page may declare sounds (`window.dmotion.sounds`); the exporter asks it on
    /// every frame and mixes what it reports.
    pub sound: bool,
}

/// One sound source found in a scene at a single frame.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioEmitter {
    pub src: PathBuf,
    /// Time in the source file, in seconds.
    pub time: f64,
    pub volume: f64,
    pub playback_rate: f64,
}

/// Collect every audible source (audio nodes and unmuted video clips) in a scene.
/// Emitters are reported in draw order, which keeps them stable from frame to frame.
pub fn collect_audio(node: &Node, out: &mut Vec<AudioEmitter>) {
    match &node.content {
        Content::Group(children) => {
            for c in children {
                collect_audio(c, out);
            }
        }
        Content::Audio(a) if a.volume > 0.0 => out.push(AudioEmitter {
            src: a.src.clone(),
            time: a.time,
            volume: a.volume,
            playback_rate: a.playback_rate,
        }),
        Content::Video(v) if v.volume > 0.0 => out.push(AudioEmitter {
            src: v.path.clone(),
            time: v.time,
            volume: v.volume,
            playback_rate: v.playback_rate,
        }),
        _ => {}
    }
}

/// Collect the HTML layers of a scene whose pages may declare sounds.
pub fn collect_sound_layers<'a>(node: &'a Node, out: &mut Vec<&'a HtmlNode>) {
    match &node.content {
        Content::Group(children) => {
            for c in children {
                collect_sound_layers(c, out);
            }
        }
        Content::Html(h) if h.sound => out.push(h),
        _ => {}
    }
}

fn centered(mut n: Node) -> Node {
    n.transform.anchor = Anchor::Relative(Vec2::HALF);
    n
}

/// An image (PNG, JPEG, WebP) from a file or URL, centred on its position.
pub fn image(path: impl Into<PathBuf>) -> Node {
    centered(Node::new(Content::Image(Box::new(ImageNode {
        source: ImageSource::File(path.into()),
        size: MediaSize::Intrinsic,
        fit: Fit::Contain,
        radius: 0.0,
    }))))
}

/// An in-memory image.
pub fn image_pixels(pixels: Arc<Pixels>) -> Node {
    centered(Node::new(Content::Image(Box::new(ImageNode {
        source: ImageSource::Pixels(pixels),
        size: MediaSize::Intrinsic,
        fit: Fit::Contain,
        radius: 0.0,
    }))))
}

/// A video frame at `time` seconds into the source. Usually created with
/// [`crate::FrameCtx::video`], which keeps the clip in sync with the timeline.
pub fn video(path: impl Into<PathBuf>, time: f64) -> Node {
    centered(Node::new(Content::Video(Box::new(VideoNode {
        path: path.into(),
        time,
        size: MediaSize::Intrinsic,
        fit: Fit::Contain,
        radius: 0.0,
        volume: 1.0,
        playback_rate: 1.0,
    }))))
}

/// A sound at `time` seconds into the source. Usually created with
/// [`crate::FrameCtx::audio`], which keeps it in sync with the timeline.
pub fn audio(src: impl Into<PathBuf>, time: f64) -> Node {
    Node::new(Content::Audio(Box::new(AudioNode {
        src: src.into(),
        time,
        volume: 1.0,
        playback_rate: 1.0,
    })))
}

fn html_node(source: HtmlSource, width: f64, height: f64) -> Node {
    centered(Node::new(Content::Html(Box::new(HtmlNode {
        source,
        css: None,
        head: None,
        width,
        height,
        frame: 0.0,
        fps: 30.0,
        duration: 1.0,
        animated: None,
        props: None,
        radius: 0.0,
        sound: false,
    }))))
}

/// An HTML layer `width × height` CSS pixels large, centred on its position. Usually
/// created with [`crate::FrameCtx::html`], which covers the frame and drives the page's
/// clock from the timeline.
pub fn html(markup: impl AsRef<str>, width: f64, height: f64) -> Node {
    html_node(HtmlSource::Inline(markup.as_ref().into()), width, height)
}

/// An HTML layer showing a local `.html` file or a URL.
pub fn html_url(src: impl Into<PathBuf>, width: f64, height: f64) -> Node {
    html_node(HtmlSource::Url(src.into()), width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::group;

    #[test]
    fn collects_audible_sources_in_order() {
        let scene = group([
            video("a.mp4", 1.0),
            group([audio("b.mp3", 2.0).volume(0.5), audio("c.mp3", 0.0).muted()]),
            video("d.mp4", 0.0).muted(),
        ]);
        let mut out = Vec::new();
        collect_audio(&scene, &mut out);
        let names: Vec<_> = out
            .iter()
            .map(|e| e.src.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.mp4", "b.mp3"]);
        assert_eq!(out[1].volume, 0.5);
        assert_eq!(out[1].time, 2.0);
    }

    #[test]
    fn audio_nodes_survive_grouping() {
        assert_eq!(group([audio("a.mp3", 0.0)]).children().len(), 1);
    }
}
