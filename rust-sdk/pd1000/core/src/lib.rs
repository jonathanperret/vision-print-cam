//! Pocket Dimensional 1000 (github.com/juliendorra/pocket-dimensional-1000, by Julien Dorra) in Rust: the engine, the viewfinder,
//! the sounds and the receipt. `no_std`, no allocation, no hardware: the camera image (`../`) and the host checks (`../check`) both
//! use it.
#![no_std]

pub mod glyphs;
/// The keys' icons, the pictures of the library (`apx::keyicon`), for this crate that does not depend on it.
#[path = "../../../apx/src/keyicon/bits.rs"]
#[allow(dead_code)]
pub mod keyicon;
pub mod hunt;
pub mod lcd;
pub mod receipt;
pub mod sound;
