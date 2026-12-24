//! The colours. The names are indices.
macro_rules! colours {
    ($($name:ident = $r:literal $g:literal $b:literal;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Index { $($name),* }
        $(pub const $name: u8 = Index::$name as u8;)*
        pub static COLOURS: &[(u8, u8, u8)] = &[$(($r, $g, $b)),*];
    };
}
colours! {
    BLACK = 18 16 26; WHITE = 250 248 240; GREY = 150 148 158; DARK = 62 58 76;
    RUG = 92 58 104; RUG2 = 106 68 118; RUG3 = 80 49 92; PETAL = 240 150 170; HEART = 250 210 90;
    FELT = 224 206 178; FELT2 = 212 192 162; STITCH = 176 140 112;
    YARD = 156 190 150; YARD2 = 144 178 138;
    CARD = 190 148 100; CARD2 = 181 139 92; CARD3 = 160 120 78; TAPE = 252 244 214;
    SATIN = 70 160 190; SATIN2 = 96 184 208; SATIN3 = 52 136 170;
    RULER = 246 214 96; RULER2 = 232 196 76; INK = 80 56 40;
    // the building blocks: roof, its border, lit wall, dark wall, windows
    A0 = 232 104 88; A1 = 250 142 122; A2 = 200 80 68; A3 = 160 58 54; A4 = 255 226 176;
    B0 = 78 164 160; B1 = 118 198 190; B2 = 58 138 136; B3 = 42 108 110; B4 = 236 246 226;
    C0 = 240 186 74; C1 = 255 214 120; C2 = 212 156 54; C3 = 170 120 42; C4 = 110 66 48;
    D0 = 116 128 206; D1 = 156 166 232; D2 = 92 102 180; D3 = 68 76 146; D4 = 252 232 150;
    E0 = 222 180 132; E1 = 240 208 166; E2 = 196 152 106; E3 = 158 118 80; E4 = 98 62 46;
    F0 = 236 144 176; F1 = 252 182 206; F2 = 206 114 148; F3 = 166 84 118; F4 = 255 244 236;
    G0 = 236 232 224; G1 = 252 250 246; G2 = 208 204 198; G3 = 170 166 164; G4 = 188 184 180;
    // tin
    RED = 222 60 60; RED2 = 164 36 48; GREEN = 74 176 96; GREEN2 = 46 126 70; BLUE = 66 116 214; BLUE2 = 42 78 158;
    ORANGE = 244 142 48; ORANGE2 = 188 98 30; VIOLET = 160 96 200; VIOLET2 = 112 62 148; CREAM = 246 232 196; CREAM2 = 200 182 142;
    GLASS = 48 72 98; SHINE = 170 214 232; TYRE = 40 36 46; BRASS = 230 186 84; BRASS2 = 176 130 50; SKIN = 250 206 166;
    VAC = 228 232 240; VAC2 = 176 184 200; MINT = 88 226 178; WARN = 255 84 96;
}

/// After the named colours: 5 reds x 6 greens x 5 blues, for the player's pictures.
pub const CUBE: u8 = COLOURS.len() as u8;
const _: () = assert!(COLOURS.len() + 150 <= 256);
/// After the cube: the shades that smooth the keys' icons, for each of these colours of letters on a card (`RUG3`): two towards
/// the card's colour, two towards the black of the symbol.
pub const ICON_INKS: [u8; 4] = [CREAM, HEART, MINT, CREAM2];
pub const ICON_SHADES: u8 = CUBE + 150;
const _: () = assert!(ICON_SHADES as usize + 4 * ICON_INKS.len() <= 256);
/// The nearest colour of the cube.
pub fn cube(rgb: [i32; 3]) -> u8 {
    let [r, g, b] = rgb.map(|v| v.clamp(0, 255));
    ((r * 4 + 127) / 255 * 30 + (g * 5 + 127) / 255 * 5 + (b * 4 + 127) / 255) as u8
}
/// Any index's colour.
pub fn colour(i: u8) -> (u8, u8, u8) {
    if i < CUBE {
        return COLOURS[i as usize];
    }
    if i >= ICON_SHADES && ((i - ICON_SHADES) as usize) < 4 * ICON_INKS.len() {
        let n = (i - ICON_SHADES) as usize;
        let (to, from) = (colour(ICON_INKS[n / 4]), colour(if n % 4 < 2 { RUG3 } else { BLACK }));
        let t = 1 + (n % 2) as u32;
        let m = |a: u8, b: u8| ((a as u32 * (3 - t) + b as u32 * t) / 3) as u8;
        return (m(from.0, to.0), m(from.1, to.1), m(from.2, to.2));
    }
    let n = (i - CUBE) as u32;
    let v = |k: u32, most: u32| (k.min(most) * 255 / most) as u8;
    (v(n / 30, 4), v(n / 5 % 6, 5), v(n % 5, 4))
}
