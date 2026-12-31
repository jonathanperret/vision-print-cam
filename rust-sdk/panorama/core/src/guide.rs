//! What the screen says of the camera's place, and the shot that waits for a yes
//! (firmware/guide.h).
use crate::stitch::{Dir, Match, Panorama, Status, max_advance, min_advance};

/// How far the camera must move after a refusal before it is asked again.
pub const REARM_PIXELS: i32 = 9;

/// A picture that the camera has frozen, waiting for SHUTTER or BACK.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Take {
    anchor: Match,
    pub held: bool,
    pub rejected: bool,
}

impl Take {
    pub fn reject(&mut self, current: Match) {
        *self = Take {
            anchor: current,
            held: false,
            rejected: current.status == Status::Lock,
        };
    }
    /// Freezes the first picture that can be joined; after a refusal, only once it has moved.
    pub fn track(&mut self, m: Match) {
        if self.held || m.status == Status::Search {
            return;
        }
        if self.rejected {
            let near = |a: i32, b: i32| (a - b).abs() < REARM_PIXELS;
            if near(m.u, self.anchor.u) && near(m.v, self.anchor.v) {
                return;
            }
            self.rejected = false;
        }
        self.held = m.status == Status::Lock;
    }
}

/// What SHUTTER joins: where it was recognised, or else as the screen shows it.
pub fn shutter_match(m: Match) -> Match {
    if m.status == Status::Lock {
        m
    } else {
        Match {
            status: Status::Manual,
            ..Match::default()
        }
    }
}

/// How far the camera is, across the sweep, from what may be joined: 0 when it may. While it is not
/// far enough yet, from the 10 rows it is guided to.
pub fn guide_offset(p: &Panorama, m: Match) -> i32 {
    if matches!(m.status, Status::Search | Status::Lock | Status::Manual) {
        return 0;
    }
    let error = p.level_error(m.v);
    if m.u < min_advance(p.w) || m.u > max_advance(p.w) {
        let fine = m.v - m.v.clamp(-10, 10);
        if fine.abs() > error.abs() {
            return fine;
        }
    }
    error
}

/// Where to move the camera.
pub fn guide_direction(p: &Panorama, m: Match) -> Dir {
    match (guide_offset(p, m), p.dir.vertical()) {
        (0, _) if m.status == Status::Reverse => p.dir.turned(2),
        (0, _) => p.dir,
        (1.., true) => Dir::Left,
        (_, true) => Dir::Right,
        (1.., false) => Dir::Up,
        (_, false) => Dir::Down,
    }
}

/// How far that is: 1 to 3, or 0 if it is not known, or nothing.
pub fn guide_steps(p: &Panorama, m: Match, aim: Dir) -> u32 {
    if matches!(m.status, Status::Search | Status::Lock) {
        return 0;
    }
    let d = if aim.vertical() != p.dir.vertical() {
        guide_offset(p, m)
    } else {
        m.u - m.u.clamp(min_advance(p.w), max_advance(p.w))
    };
    match d.abs() {
        ..=6 => 1,
        7..=16 => 2,
        _ => 3,
    }
}
