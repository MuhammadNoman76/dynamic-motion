//! Images and video clips.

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

/// A frame from a video file at a given source time.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoNode {
    pub path: PathBuf,
    /// Time in the source file, in seconds.
    pub time: f64,
    pub size: MediaSize,
    pub fit: Fit,
    pub radius: f64,
}

fn centered(mut n: Node) -> Node {
    n.transform.anchor = Anchor::Relative(Vec2::HALF);
    n
}

/// An image file (PNG, JPEG, WebP), centred on its position.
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
    }))))
}
