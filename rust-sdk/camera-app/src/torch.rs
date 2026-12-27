//! The torch: the white lamp on PB0. A short press of POWER switches it on the Photo and Video pages, also while filming, as in the stock
//! firmware; it stays lit through a lens change and a shot, and leaving the page puts it out.
use apx::{
    Key,
    hw::gpio::{Bank, Pin},
    keys::KeyEvent,
    println,
    time::Instant,
};

const LAMP: Pin = Pin::new(Bank::B, 0);
/// POWER held longer was on its way to turn the camera off, and let go in time.
const SHORT_MS: u32 = 500;

pub struct Torch {
    pub lit: bool,
    /// Since when POWER is down.
    pressed: Option<Instant>,
}

impl Torch {
    pub const fn new() -> Torch {
        Torch { lit: false, pressed: None }
    }
    /// Every key of a page with the torch: POWER acts when it is released.
    pub fn event(&mut self, e: &KeyEvent) {
        if e.key != Key::Power {
            return;
        }
        if e.pressed {
            self.pressed = Some(Instant::now());
        } else if self.pressed.take().is_some_and(|t| t.ms_since() < SHORT_MS) {
            self.set(!self.lit);
        }
    }
    pub fn off(&mut self) {
        self.pressed = None;
        if self.lit {
            self.set(false);
        }
    }
    fn set(&mut self, lit: bool) {
        self.lit = lit;
        LAMP.output(lit);
        println!("camera: torch {}", if lit { "on" } else { "off" });
    }
}
