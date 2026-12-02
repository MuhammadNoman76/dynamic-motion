//! # dm-core
//!
//! The animation math behind Dynamic Motion. Everything in this crate is pure,
//! deterministic and allocation-light so it can be evaluated millions of times
//! per render across many threads.
//!
//! - [`interpolate`] / [`interpolate_opts`]: map a frame to a value range with easing and
//!   extrapolation control.
//! - [`Easing`]: the full Penner set, CSS cubic-bezier curves and steps.
//! - [`Spring`]: physically based, closed-form damped harmonic springs.
//! - [`Track`] / [`Animated`]: keyframe tracks for any [`Lerp`] value.
//! - [`noise2d`] / [`noise3d`] / [`random`]: deterministic organic motion.
//! - [`Color`]: sRGB color with perceptual (Oklab) mixing.

pub mod color;
pub mod easing;
pub mod interpolate;
pub mod keyframes;
pub mod math;
pub mod noise;
pub mod spring;

pub use color::Color;
pub use easing::Easing;
pub use interpolate::{
    Extrapolate, InterpolateOptions, interpolate, interpolate_eased, interpolate_opts,
    interpolate_value,
};
pub use keyframes::{Animated, Keyframe, Track};
pub use math::{Lerp, Vec2, clamp01, lerp, remap, vec2};
pub use noise::{Seed, fbm2d, noise2d, noise3d, random, random_range};
pub use spring::{Spring, SpringConfig, measure_spring, spring};
