//! The eight vehicles, and who drives them.
use drive_core::fixed::q;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Medium {
    Wheels,
    /// Wheels, but it floats.
    Tub,
    Hover,
    Boat,
    Air,
}
pub struct Kind {
    pub name: &'static str,
    pub remark: &'static str,
    /// m/s, m/s2, rad/s.
    pub top: i32,
    pub pull: i32,
    pub turn: i32,
    /// How fast a slide stops, 1/s.
    pub grip: i32,
    /// Percent of the speed off the road.
    pub rough: i32,
    pub mass: i32,
    pub medium: Medium,
    /// Engine note standing still and at full speed, Hz.
    pub note: (u16, u16),
    /// Bars of the menu, of 5: speed, pull, hold.
    pub bars: [u8; 3],
}
pub const LAND: u16 = 0b1011_1111;
pub const FLOATS: u16 = 0b1110_1000;
pub const ALL: u16 = 0xff;

pub static KINDS: [Kind; 8] = [
    Kind { name: "LA PUCE", remark: "petite, jaune d'esprit, tient la route", top: q(30.0), pull: q(9.5), turn: q(1.7), grip: q(7.0), rough: 60, mass: 8, medium: Medium::Wheels, note: (62, 230), bars: [3, 3, 5] },
    Kind { name: "LA BENNE", remark: "onze tonnes et aucune patience", top: q(29.0), pull: q(8.0), turn: q(1.45), grip: q(6.0), rough: 88, mass: 30, medium: Medium::Wheels, note: (34, 96), bars: [2, 2, 4] },
    Kind { name: "LE BUGGY", remark: "surtout un moteur, avec un siège", top: q(32.0), pull: q(10.0), turn: q(1.65), grip: q(4.6), rough: 78, mass: 9, medium: Medium::Wheels, note: (55, 200), bars: [4, 4, 3] },
    Kind { name: "LA BAIGNOIRE", remark: "six roues, flotte, eau chaude en option", top: q(30.5), pull: q(9.0), turn: q(1.6), grip: q(4.8), rough: 70, mass: 12, medium: Medium::Tub, note: (48, 170), bars: [3, 3, 3] },
    Kind { name: "LA MOTONEIGE", remark: "marche aussi sans neige, étrangement", top: q(31.5), pull: q(10.0), turn: q(1.7), grip: q(5.6), rough: 80, mass: 7, medium: Medium::Wheels, note: (80, 290), bars: [4, 4, 4] },
    Kind { name: "L'AÉROGLISSEUR", remark: "glisse partout, surtout ailleurs", top: q(33.0), pull: q(8.5), turn: q(1.75), grip: q(1.9), rough: 95, mass: 11, medium: Medium::Hover, note: (90, 180), bars: [4, 3, 1] },
    Kind { name: "LE HORS-BORD", remark: "déteste les parkings", top: q(33.5), pull: q(9.0), turn: q(1.6), grip: q(2.6), rough: 20, mass: 10, medium: Medium::Boat, note: (58, 210), bars: [5, 3, 2] },
    Kind { name: "L'HÉLICO", remark: "interdit de voler plus haut que ça", top: q(32.0), pull: q(8.0), turn: q(1.7), grip: q(2.3), rough: 100, mass: 9, medium: Medium::Air, note: (24, 34), bars: [4, 2, 2] },
];

/// The others: name, and how good, in percent.
pub static DRIVERS: [(&str, i32); 5] = [("Mamie Turbo", 3), ("Le Baron", 1), ("Tata Klaxon", 0), ("Jean-Vitesse", -1), ("Tonton Bob", -3)];
pub const YOU: &str = "TOI";
