//! A quiet drive through a small town, for the Vision Print Camera 211646: everything but the hardware.
//!
//! [`Game::step`] advances the world by 1/64 s, [`Game::draw`] draws it into 320 x 240 palette indices, [`palette::build`] gives the
//! colours for the time of day. Integers only: the camera's CPU has no floating point.
#![cfg_attr(not(test), no_std)]
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

mod beside;
pub mod car;
#[rustfmt::skip]
pub mod city;
pub mod fixed;
mod game;
pub mod hud;
/// The keys' icons, the pictures of the library (`apx::keyicon`), for this crate that does not depend on it.
#[path = "../../../apx/src/keyicon/bits.rs"]
#[allow(dead_code)]
pub mod keyicon;
pub mod map;
pub mod palette;
pub mod postcard;
pub mod raster;
pub mod render;
pub mod traffic;
#[rustfmt::skip]
mod trig;

pub use beside::BesideUp;
pub use game::{Cue, Errand, Game, Held, Item, Screen, Settings, SoundState, TRAIL};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
/// One picture: palette indices, row after row.
pub type Pixels = [u8; WIDTH * HEIGHT];
/// Steps of the simulation per second.
pub const STEPS: i32 = 64;
