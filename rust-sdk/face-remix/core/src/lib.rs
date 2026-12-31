//! Cadavre exquis, or Printer Cam Face Remix (github.com/juliendorra/printer-cam-face-remix, by
//! Julien Dorra, MIT licence: ../../LICENSE-face-remix) in Rust: finding the eyes, levelling the
//! faces, the mixes, the screens, and what may be done after a print that stopped. `no_std`, no
//! allocation, no hardware: it also builds on a computer, to be compared with the original. All
//! integer arithmetic, as in the C.
#![no_std]

pub mod compose;
mod glyphs;
pub mod lcd;
pub mod paper;
pub mod screens;
pub mod tracker;

/// Called every few milliseconds by whatever takes long: the camera's drivers are served there.
pub type Poll = fn();
