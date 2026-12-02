//! The per-frame context and time-shifting containers (sequences, series, loops).

use crate::media::{audio, html, html_url, video};
use crate::node::{Content, Node};
use crate::paint::Paint;
use crate::shape::rect;
use crate::transitions::TransitionSeries;
use dm_core::{Easing, InterpolateOptions, Spring, Vec2, interpolate_opts};
use std::path::PathBuf;

/// Everything a scene function knows about "now".
///
/// Inside a [`FrameCtx::sequence`] the context is shifted: `frame` starts at 0 when the
/// sequence starts and `duration` is the sequence's duration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameCtx {
    /// Current frame. Fractional during motion-blur sub-sampling.
    pub frame: f64,
    pub fps: f64,
    pub width: f64,
    pub height: f64,
    /// Duration of the current scope in frames.
    pub duration: f64,
}

impl FrameCtx {
    pub fn new(frame: f64, fps: f64, width: f64, height: f64, duration: f64) -> Self {
        FrameCtx {
            frame,
            fps,
            width,
            height,
            duration,
        }
    }

    /// Current time in seconds.
    pub fn time(&self) -> f64 {
        self.frame / self.fps
    }

    /// Progress through the current scope, `0.0..=1.0`.
    pub fn progress(&self) -> f64 {
        if self.duration <= 1.0 {
            return 1.0;
        }
        (self.frame / (self.duration - 1.0)).clamp(0.0, 1.0)
    }

    /// Canvas centre.
    pub fn center(&self) -> Vec2 {
        Vec2::new(self.width / 2.0, self.height / 2.0)
    }

    /// Canvas size.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.width, self.height)
    }

    /// Seconds → frames.
    pub fn secs(&self, seconds: f64) -> f64 {
        seconds * self.fps
    }

    /// Frames remaining in the current scope.
    pub fn remaining(&self) -> f64 {
        self.duration - self.frame
    }

    /// Same context at a different frame.
    pub fn with_frame(&self, frame: f64) -> FrameCtx {
        FrameCtx { frame, ..*self }
    }

    /// Context shifted so that `frame` reads `delay` frames later (for staggering).
    pub fn delayed(&self, delay: f64) -> FrameCtx {
        FrameCtx {
            frame: self.frame - delay,
            ..*self
        }
    }

    /// Context for the `index`-th item of a staggered list.
    pub fn stagger(&self, index: usize, frames_per_item: f64) -> FrameCtx {
        self.delayed(index as f64 * frames_per_item)
    }

    /// `interpolate(self.frame, input, output)`, clamped.
    pub fn interpolate(&self, input: &[f64], output: &[f64]) -> f64 {
        interpolate_opts(self.frame, input, output, InterpolateOptions::default())
    }

    /// Eased, clamped interpolation over the current frame.
    pub fn ease(&self, input: &[f64], output: &[f64], easing: Easing) -> f64 {
        interpolate_opts(self.frame, input, output, InterpolateOptions::eased(easing))
    }

    /// Evaluate a spring at the current frame.
    pub fn spring(&self, s: Spring) -> f64 {
        s.at(self.frame, self.fps)
    }

    /// A full-canvas rectangle - the usual first layer of a scene.
    pub fn background(&self, paint: impl Into<Paint>) -> Node {
        rect(self.width, self.height)
            .fill(paint)
            .at(self.width / 2.0, self.height / 2.0)
    }

    /// A video clip that plays in sync with this scope, starting at the beginning of the
    /// source. Use [`FrameCtx::video_from`] to start later in the source.
    pub fn video(&self, path: impl Into<PathBuf>) -> Node {
        self.video_from(path, 0.0, 1.0)
    }

    /// A video clip starting `start` seconds into the source at `rate` playback speed.
    /// The clip's own soundtrack is part of the export; silence it with [`Node::muted`].
    pub fn video_from(&self, path: impl Into<PathBuf>, start: f64, rate: f64) -> Node {
        let mut n = video(path, start + self.time().max(0.0) * rate);
        if let Content::Video(v) = &mut n.content {
            v.playback_rate = rate;
        }
        n
    }

    /// A sound that plays in sync with this scope, from the beginning of the source.
    /// Chain [`Node::volume`] with a per-frame value for fades and ducking:
    ///
    /// ```
    /// use dm_scene::prelude::*;
    /// let ctx = FrameCtx::new(15.0, 30.0, 1920.0, 1080.0, 300.0);
    /// let music = ctx.audio("music.mp3").volume(ctx.interpolate(&[0.0, 30.0], &[0.0, 1.0]));
    /// ```
    pub fn audio(&self, src: impl Into<PathBuf>) -> Node {
        self.audio_from(src, 0.0, 1.0)
    }

    /// A sound starting `start` seconds into the source at `rate` playback speed.
    pub fn audio_from(&self, src: impl Into<PathBuf>, start: f64, rate: f64) -> Node {
        let mut n = audio(src, start + self.time().max(0.0) * rate);
        if let Content::Audio(a) = &mut n.content {
            a.playback_rate = rate;
        }
        n
    }

    /// A full-frame HTML layer: real CSS layout, web fonts, SVG, emoji, anything a browser
    /// draws. The page's clock follows this scope, so CSS animations start when the scope
    /// starts and scrub with the timeline.
    ///
    /// ```
    /// use dm_scene::prelude::*;
    /// let ctx = FrameCtx::new(0.0, 30.0, 1920.0, 1080.0, 90.0);
    /// let card = ctx
    ///     .html("<div class='card'>Hello</div>")
    ///     .css(".card { display: grid; place-items: center; height: 100%; font: 700 96px system-ui }");
    /// ```
    pub fn html(&self, markup: impl AsRef<str>) -> Node {
        self.html_layer(html(markup, self.width, self.height))
    }

    /// A full-frame HTML layer showing a local `.html` file or a URL.
    pub fn html_url(&self, src: impl Into<PathBuf>) -> Node {
        self.html_layer(html_url(src, self.width, self.height))
    }

    fn html_layer(&self, mut n: Node) -> Node {
        if let Content::Html(h) = &mut n.content {
            h.frame = self.frame;
            h.fps = self.fps;
            h.duration = self.duration;
        }
        n.pos(self.center())
    }

    /// Show `f` only during `[from, from + duration)`, with time shifted so it starts at 0.
    pub fn sequence(&self, from: f64, duration: f64, f: impl FnOnce(&FrameCtx) -> Node) -> Node {
        match self.during(from, duration) {
            Some(ctx) => f(&ctx),
            None => Node::empty(),
        }
    }

    /// Show `f` from `from` until the end of the current scope.
    pub fn sequence_from(&self, from: f64, f: impl FnOnce(&FrameCtx) -> Node) -> Node {
        self.sequence(from, self.duration - from, f)
    }

    /// The shifted context if the current frame is inside `[from, from + duration)`.
    pub fn during(&self, from: f64, duration: f64) -> Option<FrameCtx> {
        if self.frame >= from && self.frame < from + duration {
            Some(FrameCtx {
                frame: self.frame - from,
                duration,
                ..*self
            })
        } else {
            None
        }
    }

    /// Repeat `f` every `period` frames.
    pub fn looped(&self, period: f64, f: impl FnOnce(&FrameCtx) -> Node) -> Node {
        if period <= 0.0 {
            return f(self);
        }
        let ctx = FrameCtx {
            frame: self.frame.rem_euclid(period),
            duration: period,
            ..*self
        };
        f(&ctx)
    }

    /// Render `f` frozen at `frame`.
    pub fn freeze(&self, frame: f64, f: impl FnOnce(&FrameCtx) -> Node) -> Node {
        f(&self.with_frame(frame))
    }

    /// Play `f` at a different speed (`2.0` = twice as fast).
    pub fn speed(&self, rate: f64, f: impl FnOnce(&FrameCtx) -> Node) -> Node {
        let ctx = FrameCtx {
            frame: self.frame * rate,
            duration: self.duration * rate,
            ..*self
        };
        f(&ctx)
    }

    /// Back-to-back sequences.
    ///
    /// ```
    /// use dm_scene::prelude::*;
    /// let ctx = FrameCtx::new(45.0, 30.0, 1920.0, 1080.0, 90.0);
    /// let scene: Node = ctx
    ///     .series()
    ///     .then(30.0, |c| text("one"))
    ///     .then(30.0, |c| text("two"))  // active: frame 45 is 15 frames into this one
    ///     .then(30.0, |c| text("three"))
    ///     .into();
    /// ```
    pub fn series(&self) -> Series<'_> {
        Series {
            ctx: self,
            cursor: 0.0,
            nodes: Vec::new(),
        }
    }

    /// Scenes joined by animated transitions (fade, slide, wipe, zoom, iris, ...).
    pub fn transitions<'a>(&'a self) -> TransitionSeries<'a> {
        TransitionSeries::new(self)
    }
}

/// Sequences placed one after another. See [`FrameCtx::series`].
pub struct Series<'a> {
    ctx: &'a FrameCtx,
    cursor: f64,
    nodes: Vec<Node>,
}

impl Series<'_> {
    /// Append a sequence lasting `duration` frames.
    pub fn then(mut self, duration: f64, f: impl FnOnce(&FrameCtx) -> Node) -> Self {
        let n = self.ctx.sequence(self.cursor, duration, f);
        if !n.is_empty() {
            self.nodes.push(n);
        }
        self.cursor += duration;
        self
    }

    /// Insert a gap. Negative values make the next sequence overlap the previous one.
    pub fn gap(mut self, frames: f64) -> Self {
        self.cursor += frames;
        self
    }

    /// Total length so far.
    pub fn duration(&self) -> f64 {
        self.cursor
    }

    pub fn build(self) -> Node {
        crate::node::group(self.nodes)
    }
}

impl From<Series<'_>> for Node {
    fn from(s: Series<'_>) -> Self {
        s.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::*;

    fn ctx(frame: f64) -> FrameCtx {
        FrameCtx::new(frame, 30.0, 100.0, 100.0, 90.0)
    }

    #[test]
    fn sequence_shifts_time() {
        let mut seen = None;
        ctx(40.0).sequence(30.0, 20.0, |c| {
            seen = Some((c.frame, c.duration));
            empty()
        });
        assert_eq!(seen, Some((10.0, 20.0)));
        let n = ctx(10.0).sequence(30.0, 20.0, |_| rect(1.0, 1.0));
        assert!(n.is_empty());
    }

    #[test]
    fn series_picks_active() {
        let mut hits = vec![];
        let _ = ctx(45.0)
            .series()
            .then(30.0, |c| {
                hits.push(("a", c.frame));
                rect(1.0, 1.0)
            })
            .then(30.0, |c| {
                hits.push(("b", c.frame));
                rect(1.0, 1.0)
            })
            .build();
        assert_eq!(hits, vec![("b", 15.0)]);
    }

    #[test]
    fn looped_wraps() {
        let mut f = 0.0;
        ctx(65.0).looped(30.0, |c| {
            f = c.frame;
            empty()
        });
        assert_eq!(f, 5.0);
    }
}
