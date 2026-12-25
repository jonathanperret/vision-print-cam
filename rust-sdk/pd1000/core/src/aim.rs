//! Aiming, from game.h's `game_frame`: how strong the resonance is, when a presence is held, and what is heard.
use crate::hunt::scan;
use crate::lcd::Profiles;
use crate::sound::{CONTACT, PULSE};

/// How much the reticle has to stand out on both graphs, in percent of the rest.
const STANDOUT: u32 = 180;
/// How long, in ms.
const HOLD: u32 = 1000;
/// Longer than this between two pictures and the hold starts again.
pub const LATE: u32 = 350;

pub struct Aim {
    /// How long the presence has been held, 0 to 1000 ms.
    pub charge: u32,
    /// The resonance, 0 to 100.
    pub strength: u32,
    /// The kind of detail of the presence held, 0 when there is none: the shot can be taken when it is not 0.
    pub band: u32,
    /// When the last picture came.
    last: Option<u32>,
    standing: bool,
    next_pulse: u32,
}

impl Aim {
    pub const fn new() -> Self {
        Aim { charge: 0, strength: 0, band: 0, last: None, standing: false, next_pulse: 0 }
    }
    pub fn reset(&mut self) {
        (self.charge, self.band, self.last, self.standing) = (0, 0, None, false);
    }
    /// Whether the shot can be taken now.
    pub fn ready(&self, now: u32) -> bool {
        self.band != 0 && self.last.is_some_and(|last| now.wrapping_sub(last) <= LATE)
    }
    /// A new 320 x 240 picture at `now` ms: measures it, and says which sound to start.
    pub fn frame(&mut self, scene: &[u8], profiles: &mut Profiles, now: u32) -> Option<u32> {
        let found = scan(scene, 320, 160, 120);
        let (a, b) = profiles.measure(scene);
        let r = a.min(b);
        let dt = match self.last {
            Some(last) if now.wrapping_sub(last) <= LATE => now.wrapping_sub(last),
            _ => {
                self.reset();
                0
            }
        };
        self.last = Some(now);
        let was = self.standing;
        self.standing = found >> 8 != 0 && r >= STANDOUT;
        if !self.standing {
            self.charge = self.charge.saturating_sub(2 * dt);
        } else if was {
            self.charge = (self.charge + dt).min(HOLD);
        }
        let before = self.band;
        self.band = if self.standing && self.charge == HOLD { found >> 8 } else { 0 };
        self.strength = (found & 255) * ((r.clamp(100, STANDOUT) - 100) * 100 / (STANDOUT - 100)) / 100;
        if self.band != 0 && before == 0 {
            self.next_pulse = now.wrapping_add(1050);
            Some(CONTACT)
        } else if self.strength > 3 && now.wrapping_sub(self.next_pulse) as i32 >= 0 {
            self.next_pulse = now.wrapping_add(1750 - 12 * self.strength);
            Some(PULSE)
        } else {
            None
        }
    }
}

impl Default for Aim {
    fn default() -> Self {
        Self::new()
    }
}
