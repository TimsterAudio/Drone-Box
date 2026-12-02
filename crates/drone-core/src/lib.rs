//! Drone Box's sound engine and patch format: plain Rust, with no UI or audio-device code, so it can be
//! unit tested and checked against the browser version (see `golden`).

// Index loops read best in the per-sample DSP code.
#![allow(clippy::needless_range_loop)]

pub mod dsp;
pub mod engine;
pub mod expr;
pub mod fx;
pub mod golden;
pub mod keys;
pub mod looper;
pub mod params;
pub mod patch;
pub mod seq;
pub mod transport;

pub use engine::{Engine, Params};
pub use patch::Patch;
