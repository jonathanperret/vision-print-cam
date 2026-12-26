//! The AppoTech JT5295 of the Vision Print Camera 211646, from its start to its devices, without any C. The reference is what the camera's own
//! firmware does (../../re/), given by its addresses in RAM (`stock 0x02……`).
//!
//! No interrupts: the drivers are polled, by [`service::poll`], which every wait calls.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod adc;
pub mod audio;
pub mod battery;
pub mod cache;
pub mod clock;
pub mod cold;
pub mod console;
pub mod end;
pub mod exception;
pub mod flash;
pub mod saved;
pub mod global;
pub mod gpio;
pub mod heap;
mod intrinsics;
pub mod keys;
pub mod lcd;
pub mod pmic;
pub mod rotate;
#[cfg(feature = "rt")]
pub mod rt;
pub mod sd;
pub mod service;
pub mod spr;
pub mod time;
#[cfg(feature = "rt")]
pub mod usb;
pub mod watchdog;
