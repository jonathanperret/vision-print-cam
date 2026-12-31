//! Pocket Dimensional 1000 (github.com/juliendorra/pocket-dimensional-1000, by Julien Dorra) in Rust: the engine, the viewfinder,
//! the sounds and the receipt. `no_std`, no allocation, no hardware: it also builds on a computer, to be
//! compared with the original.
#![no_std]

pub mod aim;
pub mod alert;
mod anatomy;
pub mod collection;
pub mod glyphs;
pub mod hunt;
pub mod lcd;
pub mod receipt;
mod relief;
pub mod sound;
pub mod species;
pub mod zone;
