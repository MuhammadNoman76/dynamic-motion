//! Compositions: a named, sized, timed scene function with typed input props.

use crate::audio::AudioTrack;
use crate::ctx::FrameCtx;
use crate::fonts::GoogleFont;
use crate::node::Node;
use anyhow::{Context, Result};
use dm_core::Color;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

/// A scene function: frame context in, scene description out.
pub type SceneFn = Arc<dyn Fn(&FrameCtx) -> Node + Send + Sync>;

type Factory = Arc<dyn Fn(&Value, &mut Meta) -> Result<SceneFn> + Send + Sync>;

/// Size, timing and appearance of a composition.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Meta {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Duration in frames.
    pub duration: u32,
    /// Canvas background. Use [`Color::TRANSPARENT`] for alpha-channel exports.
    pub background: Color,
}

impl Meta {
    pub fn seconds(&self) -> f64 {
        self.duration as f64 / self.fps
    }
}

/// A renderable video definition.
#[derive(Clone)]
pub struct Composition {
    pub meta: Meta,
    pub description: String,
    pub audio: Vec<AudioTrack>,
    /// Font files, directories or URLs.
    pub fonts: Vec<PathBuf>,
    pub google_fonts: Vec<GoogleFont>,
    default_props: Value,
    factory: Factory,
}

impl std::fmt::Debug for Composition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Composition")
            .field("meta", &self.meta)
            .field("default_props", &self.default_props)
            .finish_non_exhaustive()
    }
}

impl Composition {
    /// A composition without input props.
    pub fn new(
        id: impl Into<String>,
        width: u32,
        height: u32,
        fps: f64,
        duration: u32,
        scene: impl Fn(&FrameCtx) -> Node + Send + Sync + 'static,
    ) -> Self {
        let scene: SceneFn = Arc::new(scene);
        Composition {
            meta: Meta {
                id: id.into(),
                width,
                height,
                fps,
                duration,
                background: Color::BLACK,
            },
            description: String::new(),
            audio: Vec::new(),
            fonts: Vec::new(),
            google_fonts: Vec::new(),
            default_props: Value::Object(Default::default()),
            factory: Arc::new(move |_, _| Ok(scene.clone())),
        }
    }

    /// A composition parameterised by typed props `P`. Defaults come from `P::default()`
    /// and can be overridden at render time with JSON (`--props '{"title": "Hi"}'`).
    ///
    /// ```
    /// use dm_scene::prelude::*;
    /// #[derive(serde::Serialize, serde::Deserialize, Default)]
    /// struct Props { title: String }
    ///
    /// let comp = Composition::with_props("Title", 1920, 1080, 30.0, 90, |ctx, p: &Props| {
    ///     text(p.title.clone()).at(ctx.width / 2.0, ctx.height / 2.0)
    /// });
    /// ```
    pub fn with_props<P>(
        id: impl Into<String>,
        width: u32,
        height: u32,
        fps: f64,
        duration: u32,
        scene: impl Fn(&FrameCtx, &P) -> Node + Send + Sync + 'static,
    ) -> Self
    where
        P: DeserializeOwned + Serialize + Default + Send + Sync + 'static,
    {
        let scene = Arc::new(scene);
        let default_props =
            serde_json::to_value(P::default()).unwrap_or(Value::Object(Default::default()));
        Composition {
            meta: Meta {
                id: id.into(),
                width,
                height,
                fps,
                duration,
                background: Color::BLACK,
            },
            description: String::new(),
            audio: Vec::new(),
            fonts: Vec::new(),
            google_fonts: Vec::new(),
            default_props,
            factory: Arc::new(move |value, _meta| {
                let props: P = serde_json::from_value(value.clone())
                    .context("input props do not match the composition's props type")?;
                let props = Arc::new(props);
                let scene = scene.clone();
                Ok(Arc::new(move |ctx: &FrameCtx| scene(ctx, &props)) as SceneFn)
            }),
        }
    }

    /// Derive size/duration/fps from props before rendering (e.g. duration from a data
    /// set or a voice-over length).
    pub fn calculate_metadata<P>(
        mut self,
        f: impl Fn(&P, &mut Meta) + Send + Sync + 'static,
    ) -> Self
    where
        P: DeserializeOwned + 'static,
    {
        let inner = self.factory.clone();
        self.factory = Arc::new(move |value, meta| {
            let props: P = serde_json::from_value(value.clone())
                .context("input props do not match the composition's props type")?;
            f(&props, meta);
            inner(value, meta)
        });
        self
    }

    pub fn background(mut self, c: Color) -> Self {
        self.meta.background = c;
        self
    }

    pub fn describe(mut self, text: impl Into<String>) -> Self {
        self.description = text.into();
        self
    }

    /// Add a soundtrack.
    pub fn audio(mut self, track: AudioTrack) -> Self {
        self.audio.push(track);
        self
    }

    /// Register a font file (TTF/OTF/TTC), a directory of fonts or a font URL used by
    /// this composition.
    pub fn font(mut self, path: impl Into<PathBuf>) -> Self {
        self.fonts.push(path.into());
        self
    }

    /// Use a Google Fonts family, downloaded on first use and cached:
    ///
    /// ```
    /// use dm_scene::prelude::*;
    /// let comp = Composition::new("Title", 1920, 1080, 30.0, 90, |ctx| {
    ///     text("Hello").font("Playfair Display").weight(700).pos(ctx.center())
    /// })
    /// .google_font("Playfair Display", &[400, 700]);
    /// ```
    pub fn google_font(mut self, family: impl Into<String>, weights: &[u16]) -> Self {
        self.google_fonts
            .push(GoogleFont::new(family).weights(weights));
        self
    }

    /// A composition whose scene (and metadata) is produced from the input props by
    /// `factory`. This is the general form behind [`Composition::new`] and
    /// [`Composition::with_props`], used by bridges to other languages.
    pub fn from_factory(
        meta: Meta,
        default_props: Value,
        factory: impl Fn(&Value, &mut Meta) -> Result<SceneFn> + Send + Sync + 'static,
    ) -> Self {
        Composition {
            meta,
            description: String::new(),
            audio: Vec::new(),
            fonts: Vec::new(),
            google_fonts: Vec::new(),
            default_props,
            factory: Arc::new(factory),
        }
    }

    pub fn id(&self) -> &str {
        &self.meta.id
    }

    pub fn default_props(&self) -> &Value {
        &self.default_props
    }

    /// Bind props (merged over the defaults) and produce something renderable.
    pub fn resolve(&self, input: Option<&Value>) -> Result<Resolved> {
        let props = merge_props(&self.default_props, input);
        let mut meta = self.meta.clone();
        let scene = (self.factory)(&props, &mut meta)?;
        anyhow::ensure!(
            meta.width > 0 && meta.height > 0,
            "composition size must be positive"
        );
        anyhow::ensure!(meta.fps > 0.0, "fps must be positive");
        anyhow::ensure!(meta.duration > 0, "duration must be at least one frame");
        Ok(Resolved {
            meta,
            scene,
            audio: self.audio.clone(),
            fonts: self.fonts.clone(),
            google_fonts: self.google_fonts.clone(),
            props,
        })
    }
}

fn merge_props(defaults: &Value, input: Option<&Value>) -> Value {
    match (defaults, input) {
        (_, None) => defaults.clone(),
        (Value::Object(d), Some(Value::Object(i))) => {
            let mut out = d.clone();
            for (k, v) in i {
                out.insert(k.clone(), v.clone());
            }
            Value::Object(out)
        }
        (_, Some(i)) => i.clone(),
    }
}

/// A composition bound to concrete props, ready to render.
#[derive(Clone)]
pub struct Resolved {
    pub meta: Meta,
    pub scene: SceneFn,
    pub audio: Vec<AudioTrack>,
    pub fonts: Vec<PathBuf>,
    pub google_fonts: Vec<GoogleFont>,
    pub props: Value,
}

impl Resolved {
    /// The root context at `frame`.
    pub fn ctx(&self, frame: f64) -> FrameCtx {
        FrameCtx::new(
            frame,
            self.meta.fps,
            self.meta.width as f64,
            self.meta.height as f64,
            self.meta.duration as f64,
        )
    }

    /// Evaluate the scene at `frame`.
    pub fn node_at(&self, frame: f64) -> Node {
        (self.scene)(&self.ctx(frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::*;
    use serde::Deserialize;

    #[derive(Serialize, Deserialize, Default)]
    struct P {
        n: u32,
        label: String,
    }

    #[test]
    fn props_merge_and_metadata() {
        let c = Composition::with_props("x", 100, 100, 30.0, 10, |_, p: &P| {
            text(format!("{} {}", p.label, p.n))
        })
        .calculate_metadata(|p: &P, m| m.duration = p.n.max(1));
        let r = c
            .resolve(Some(&serde_json::json!({"n": 42})))
            .expect("resolve");
        assert_eq!(r.meta.duration, 42);
        assert_eq!(r.props["label"], "");
        assert!(c.resolve(Some(&serde_json::json!({"n": "bad"}))).is_err());
    }
}
