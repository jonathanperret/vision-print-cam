//! Panorama, Julien Dorra's camera program (github.com/juliendorra/printer-cam-panorama, commit
//! `50d67b6`, with `printer-cam-lib` at `e409781`; MIT, ../LICENSE), ported from C to Rust: the
//! same algorithms, constants, screens and texts. No hardware, no allocation, integers only.
//!
//! A shot is 320 x 240 luma, turned so that the sweep always goes the same way ([`stitch`]): `u`
//! runs along it, `v` across. Pictures of the panorama are kept a column after the other.
//!
//! What takes long calls an [`Idle`] now and then, so that the program can serve the camera.
#![cfg_attr(not(test), no_std)]

pub mod alert;
pub mod cache;
pub mod engrave;
mod glyphs;
pub mod guide;
pub mod lcd;
pub mod raster;
pub mod screens;
pub mod stitch;

/// Called every few milliseconds of a long calculation.
pub type Idle = fn();
