//! Windup Post: a clockwork postman carries parcels through a toy town laid out on a rug, on foot or in any tin car they borrow, while
//! robot vacuums tidy away whoever makes a mess. Pictures the player takes hang on the roofs. Everything but the hardware.
//!
//! [`Game::step`] advances the world by 1/64 s, [`Game::draw`] draws it into 320 x 240 palette indices ([`palette::colour`]).
//! Integers only. World: x to the east, y to the south, in 1/65536 pixel; angles: 65536 to the turn, 0 = north, clockwise.
#![cfg_attr(not(test), no_std)]

pub mod album;
mod draw;
mod game;
pub mod palette;
pub mod sheet;
mod tiles;
pub mod town;

pub use drive_core::{BesideUp, HEIGHT, Held, Pixels, STEPS, WIDTH, hud, keyicon, raster};

/// The keys named on the screen, as the markers of their icons: each help line takes its keys from here.
pub mod keys {
    pub const GO: char = '△';
    pub const STOP: char = '▽';
    pub const LEFT: char = '↩';
    pub const RIGHT: char = 'Ⓜ';
    /// In and out of a car.
    pub const CAR: char = '⎙';
    /// Marble or horn; starts; takes the picture.
    pub const SHUTTER: char = '📷';
    pub const PORTRAIT: char = '↩';
    pub const SHEET: char = '⎙';
    /// The viewfinder: give up the portrait, change lens.
    pub const NO: char = '↩';
    pub const LENS: char = 'Ⓜ';
}
pub use album::Album;
pub use game::{Car, Cue, Driver, Game, Job, Kind, Screen, SoundState};
