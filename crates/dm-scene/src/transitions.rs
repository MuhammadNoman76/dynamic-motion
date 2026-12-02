//! Scene-to-scene transitions.

use crate::ctx::FrameCtx;
use crate::node::{Node, group};
use crate::shape::{circle, rect};
use dm_core::{Easing, Spring, SpringConfig};
use serde::{Deserialize, Serialize};

/// Where an incoming scene enters from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    FromLeft,
    #[default]
    FromRight,
    FromTop,
    FromBottom,
}

impl Direction {
    /// Unit vector pointing from the centre towards the side the scene enters from.
    fn vector(self) -> (f64, f64) {
        match self {
            Direction::FromLeft => (-1.0, 0.0),
            Direction::FromRight => (1.0, 0.0),
            Direction::FromTop => (0.0, -1.0),
            Direction::FromBottom => (0.0, 1.0),
        }
    }
}

/// The visual style of a transition.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum TransitionKind {
    /// Cross-dissolve.
    Fade,
    /// Incoming pushes the outgoing scene off screen.
    Slide { direction: Direction },
    /// Incoming slides over the static outgoing scene.
    Cover { direction: Direction },
    /// Hard (optionally feathered) wipe revealing the incoming scene.
    Wipe {
        direction: Direction,
        #[serde(default)]
        feather: f64,
    },
    /// Outgoing zooms through, incoming settles in.
    Zoom,
    /// Circular reveal from the centre.
    Iris,
    /// Dissolve through blur.
    Blur,
}

/// A transition between two scenes in a [`TransitionSeries`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub kind: TransitionKind,
    /// Overlap in frames.
    pub duration: f64,
    pub easing: Easing,
    /// Drive progress with a spring instead of an easing curve.
    pub spring: Option<SpringConfig>,
}

impl Transition {
    pub fn new(kind: TransitionKind, duration: f64) -> Self {
        Transition {
            kind,
            duration,
            easing: Easing::InOutCubic,
            spring: None,
        }
    }
    pub fn fade(duration: f64) -> Self {
        Transition::new(TransitionKind::Fade, duration)
    }
    pub fn slide(direction: Direction, duration: f64) -> Self {
        Transition::new(TransitionKind::Slide { direction }, duration)
    }
    pub fn cover(direction: Direction, duration: f64) -> Self {
        Transition::new(TransitionKind::Cover { direction }, duration)
    }
    pub fn wipe(direction: Direction, duration: f64) -> Self {
        Transition::new(
            TransitionKind::Wipe {
                direction,
                feather: 0.0,
            },
            duration,
        )
    }
    pub fn zoom(duration: f64) -> Self {
        Transition::new(TransitionKind::Zoom, duration)
    }
    pub fn iris(duration: f64) -> Self {
        Transition::new(TransitionKind::Iris, duration)
    }
    pub fn blur(duration: f64) -> Self {
        Transition::new(TransitionKind::Blur, duration)
    }

    pub fn ease(mut self, e: Easing) -> Self {
        self.easing = e;
        self
    }

    pub fn spring(mut self, c: SpringConfig) -> Self {
        self.spring = Some(c);
        self
    }

    /// Soft edge for wipes, in pixels.
    pub fn feather(mut self, px: f64) -> Self {
        if let TransitionKind::Wipe { feather, .. } = &mut self.kind {
            *feather = px;
        }
        self
    }

    fn progress(&self, frame: f64, fps: f64) -> f64 {
        if self.duration <= 0.0 {
            return 1.0;
        }
        match self.spring {
            Some(c) => Spring::new()
                .config(c)
                .duration(self.duration)
                .at(frame, fps),
            None => self.easing.apply(frame / self.duration),
        }
    }

    /// Apply to the incoming scene, `p` going 0 → 1.
    pub fn enter(&self, node: Node, p: f64, ctx: &FrameCtx) -> Node {
        let (w, h) = (ctx.width, ctx.height);
        let pc = p.clamp(0.0, 1.0);
        match self.kind {
            TransitionKind::Fade => node.opacity(pc),
            TransitionKind::Slide { direction } | TransitionKind::Cover { direction } => {
                let (dx, dy) = direction.vector();
                group([node]).offset(dx * w * (1.0 - p), dy * h * (1.0 - p))
            }
            TransitionKind::Wipe { direction, feather } => {
                let m = match direction {
                    Direction::FromLeft => rect(w * pc + feather * 2.0, h * 3.0)
                        .anchor(0.0, 0.5)
                        .at(-feather * 2.0, h / 2.0),
                    Direction::FromRight => rect(w * pc + feather * 2.0, h * 3.0)
                        .anchor(1.0, 0.5)
                        .at(w + feather * 2.0, h / 2.0),
                    Direction::FromTop => rect(w * 3.0, h * pc + feather * 2.0)
                        .anchor(0.5, 0.0)
                        .at(w / 2.0, -feather * 2.0),
                    Direction::FromBottom => rect(w * 3.0, h * pc + feather * 2.0)
                        .anchor(0.5, 1.0)
                        .at(w / 2.0, h + feather * 2.0),
                };
                group([node]).mask(m.blur(feather))
            }
            TransitionKind::Zoom => about_center(node, ctx, 0.85 + 0.15 * p).opacity(pc),
            TransitionKind::Iris => {
                let r = (w.hypot(h) / 2.0) * pc;
                group([node]).mask(circle(r.max(0.01)).at(w / 2.0, h / 2.0))
            }
            TransitionKind::Blur => node.blur((1.0 - pc) * 40.0).opacity(pc),
        }
    }

    /// Apply to the outgoing scene, `q` going 0 → 1.
    pub fn exit(&self, node: Node, q: f64, ctx: &FrameCtx) -> Node {
        let (w, h) = (ctx.width, ctx.height);
        let qc = q.clamp(0.0, 1.0);
        match self.kind {
            TransitionKind::Slide { direction } => {
                let (dx, dy) = direction.vector();
                group([node]).offset(-dx * w * q, -dy * h * q)
            }
            TransitionKind::Zoom => about_center(node, ctx, 1.0 + 0.35 * qc).opacity(1.0 - qc),
            TransitionKind::Blur => node.blur(qc * 40.0),
            TransitionKind::Cover { .. } => node.brightness(1.0 - 0.35 * qc),
            _ => node,
        }
    }
}

fn about_center(node: Node, ctx: &FrameCtx, s: f64) -> Node {
    let (cx, cy) = (ctx.width / 2.0, ctx.height / 2.0);
    group([node]).pivot(cx, cy).at(cx, cy).scale(s)
}

enum Item<'a> {
    Scene {
        duration: f64,
        render: Box<dyn FnOnce(&FrameCtx) -> Node + 'a>,
    },
    Transition(Transition),
}

/// Scenes joined by overlapping transitions. A transition before the first scene animates
/// it in; a transition after the last scene animates it out.
///
/// ```
/// use dm_scene::prelude::*;
/// let ctx = FrameCtx::new(70.0, 30.0, 1920.0, 1080.0, 150.0);
/// let ts = ctx
///     .transitions()
///     .scene(80.0, |c| c.background(Color::RED))
///     .transition(Transition::slide(Direction::FromRight, 20.0))
///     .scene(80.0, |c| c.background(Color::BLUE));
/// assert_eq!(ts.duration(), 140.0);
/// let node: Node = ts.into();
/// ```
pub struct TransitionSeries<'a> {
    ctx: &'a FrameCtx,
    items: Vec<Item<'a>>,
}

impl<'a> TransitionSeries<'a> {
    pub fn new(ctx: &'a FrameCtx) -> Self {
        TransitionSeries {
            ctx,
            items: Vec::new(),
        }
    }

    /// Append a scene lasting `duration` frames.
    pub fn scene(mut self, duration: f64, f: impl FnOnce(&FrameCtx) -> Node + 'a) -> Self {
        self.items.push(Item::Scene {
            duration,
            render: Box::new(f),
        });
        self
    }

    /// Add a transition between the previous and the next scene.
    pub fn transition(mut self, t: Transition) -> Self {
        self.items.push(Item::Transition(t));
        self
    }

    /// Total duration: sum of scenes minus overlaps.
    pub fn duration(&self) -> f64 {
        let mut total = 0.0;
        let mut seen_scene = false;
        let mut pending = 0.0;
        for item in &self.items {
            match item {
                Item::Scene { duration, .. } => {
                    if seen_scene {
                        total -= pending;
                    }
                    total += duration;
                    seen_scene = true;
                    pending = 0.0;
                }
                Item::Transition(t) => pending = t.duration,
            }
        }
        total
    }

    pub fn build(self) -> Node {
        struct Placed<'a> {
            start: f64,
            duration: f64,
            render: Box<dyn FnOnce(&FrameCtx) -> Node + 'a>,
            enter: Option<Transition>,
            exit: Option<Transition>,
        }
        let mut placed: Vec<Placed> = Vec::new();
        let mut cursor = 0.0;
        let mut pending: Option<Transition> = None;
        for item in self.items {
            match item {
                Item::Scene { duration, render } => {
                    let overlap = if placed.is_empty() {
                        0.0
                    } else {
                        pending.map(|t| t.duration).unwrap_or(0.0)
                    };
                    let start = (cursor - overlap).max(0.0);
                    placed.push(Placed {
                        start,
                        duration,
                        render,
                        enter: pending.take(),
                        exit: None,
                    });
                    cursor = start + duration;
                }
                Item::Transition(t) => {
                    if let Some(last) = placed.last_mut() {
                        last.exit = Some(t);
                    }
                    pending = Some(t);
                }
            }
        }

        let f = self.ctx.frame;
        let mut out = Vec::new();
        for p in placed {
            if f < p.start || f >= p.start + p.duration {
                continue;
            }
            let local = FrameCtx {
                frame: f - p.start,
                duration: p.duration,
                ..*self.ctx
            };
            let mut node = (p.render)(&local);
            if let Some(t) = p.enter {
                let into = f - p.start;
                if into < t.duration {
                    node = t.enter(node, t.progress(into, self.ctx.fps), self.ctx);
                }
            }
            if let Some(t) = p.exit {
                let into = f - (p.start + p.duration - t.duration);
                if into >= 0.0 {
                    node = t.exit(node, t.progress(into, self.ctx.fps), self.ctx);
                }
            }
            out.push(node);
        }
        group(out)
    }
}

impl<'a> From<TransitionSeries<'a>> for Node {
    fn from(t: TransitionSeries<'a>) -> Self {
        t.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::*;

    #[test]
    fn overlap_renders_both() {
        let ctx = FrameCtx::new(85.0, 30.0, 100.0, 100.0, 200.0);
        let n = ctx
            .transitions()
            .scene(100.0, |_| rect(1.0, 1.0))
            .transition(Transition::fade(30.0))
            .scene(100.0, |_| rect(2.0, 2.0))
            .build();
        assert_eq!(n.children().len(), 2);
    }

    #[test]
    fn outside_overlap_renders_one() {
        let ctx = FrameCtx::new(50.0, 30.0, 100.0, 100.0, 200.0);
        let n = ctx
            .transitions()
            .scene(100.0, |_| rect(1.0, 1.0))
            .transition(Transition::fade(30.0))
            .scene(100.0, |_| rect(2.0, 2.0))
            .build();
        assert_eq!(n.children().len(), 1);
    }

    #[test]
    fn durations() {
        let ctx = FrameCtx::new(0.0, 30.0, 100.0, 100.0, 200.0);
        let ts = ctx
            .transitions()
            .transition(Transition::fade(10.0))
            .scene(50.0, |_| empty())
            .transition(Transition::fade(10.0))
            .scene(50.0, |_| empty())
            .transition(Transition::fade(10.0));
        assert_eq!(ts.duration(), 90.0);
    }
}
