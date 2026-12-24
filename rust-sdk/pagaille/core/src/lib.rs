//! La Grande Pagaille: races in odd vehicles over hills, water, snow and other planets, with two commentators who do not help.
//! Everything but the hardware.
//!
//! [`Game::step`] advances the world by 1/64 s, [`Game::draw_and`] draws it into 320 x 240 palette indices, [`palette::build`] gives
//! the colours of a circuit. Integers only: the camera's CPU has no floating point.
//! World: x to the east, z to the north, y up; angles: 65536 to the turn, 0 = north, clockwise.
#![cfg_attr(not(test), no_std)]
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

extern crate alloc;

pub mod diploma;
mod game;
pub mod hud;
mod models;
pub mod palette;
mod race;
mod render;
pub mod talk;
pub mod tracks;
pub mod vehicles;
pub mod world;

pub use drive_core::{BesideUp, HEIGHT, Held, Pixels, STEPS, WIDTH, fixed, hud::Line, keyicon, raster};
pub use game::{Cue, Game, Item, Mode, Screen, SoundState};
pub use race::{Controls, Race, Racer};
