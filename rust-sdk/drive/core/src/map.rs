//! Reading the town's tables ([`crate::city`]).
use crate::city::*;
use crate::fixed::{heading, wrap};

pub const TILES: i32 = 32;
/// A tile's side, 1/256 m.
pub const TILE: i32 = 32 * 256;

/// A flat polygon on the ground: corners in 1/8 m within the tile. `kind`: bits 0..3 what, bit 4 only drawn close by.
#[derive(Clone, Copy)]
pub struct Poly {
    pub first: u16,
    pub n: u8,
    pub kind: u8,
}
/// type, x, z, w, d (1/8 m), h (1/4 m), a, b.
#[derive(Clone, Copy)]
pub struct Obj(pub [u8; 8]);

/// A lane from one tile edge to another.
#[derive(Clone, Copy)]
pub struct Edge {
    pub first: u16,
    pub n: u8,
    /// The lanes that go on from its end; 0xffff none.
    pub next: [u16; 3],
    /// Junction number, 0 none.
    pub junction: u8,
    pub lights: u8,
    /// 0 straight on, 1 right, 3 left.
    pub turn: u8,
    /// Directions of travel in and out: 0 N, 1 E, 2 S, 3 W.
    pub from: u8,
    pub to: u8,
    /// km/h.
    pub limit: u8,
    /// 1/16 m.
    pub length: u16,
}

pub mod kind {
    pub const ASPHALT: u8 = 0;
    pub const PAVE: u8 = 1;
    pub const LINE: u8 = 2;
    pub const EARTH: u8 = 5;
    pub const WATER: u8 = 6;
}
pub mod obj {
    pub const BOX: u8 = 0;
    pub const GABLE: u8 = 1;
    pub const TREE: u8 = 2;
    pub const FIR: u8 = 3;
    pub const LAMP: u8 = 4;
    pub const LIGHT: u8 = 5;
    pub const PARKED: u8 = 6;
    pub const WALL: u8 = 7;
    pub const CHURCH: u8 = 8;
    pub const FOUNTAIN: u8 = 9;
    pub const MILL: u8 = 10;
    pub const STALL: u8 = 11;
    pub const BOAT: u8 = 12;
    pub const HEDGE: u8 = 13;
    pub const SHOP: u8 = 14;
    pub const PERSON: u8 = 15;
    pub const BENCH: u8 = 16;
    pub const RAIL: u8 = 17;
}

pub fn tile_at(x: i32, z: i32) -> Option<usize> {
    let (tx, tz) = (x.div_euclid(TILE), z.div_euclid(TILE));
    tile(tx, tz)
}
pub fn tile(tx: i32, tz: i32) -> Option<usize> {
    ((tx as u32) < TILES as u32 && (tz as u32) < TILES as u32).then_some((tz * TILES + tx) as usize)
}
pub fn polys(t: usize) -> &'static [Poly] {
    &POLYS[POLY_INDEX[t] as usize..POLY_INDEX[t + 1] as usize]
}
pub fn verts(p: &Poly) -> &'static [[u16; 2]] {
    &VERTS[p.first as usize..p.first as usize + p.n as usize]
}
pub fn objects(t: usize) -> &'static [Obj] {
    &OBJS[OBJ_INDEX[t] as usize..OBJ_INDEX[t + 1] as usize]
}
pub fn edges(t: usize) -> &'static [u16] {
    &TILE_EDGES[TILE_EDGE_INDEX[t] as usize..TILE_EDGE_INDEX[t + 1] as usize]
}
/// Heights of a tile's corners, 1/256 m: (x0 z0), (x1 z0), (x0 z1), (x1 z1).
pub fn corners(tx: i32, tz: i32) -> [i32; 4] {
    let at = |x: i32, z: i32| HEIGHTS[(z * (TILES + 1) + x) as usize] as i32 * 32;
    [at(tx, tz), at(tx + 1, tz), at(tx, tz + 1), at(tx + 1, tz + 1)]
}
/// Ground height at (x, z), all in 1/256 m.
pub fn height(x: i32, z: i32) -> i32 {
    let (x, z) = (x.clamp(0, TILE * TILES - 1), z.clamp(0, TILE * TILES - 1));
    let h = corners(x / TILE, z / TILE);
    bilinear(&h, x % TILE, z % TILE)
}
/// Height within a tile at (u, w), 0..8192.
#[inline]
pub fn bilinear(h: &[i32; 4], u: i32, w: i32) -> i32 {
    if h[0] == h[1] && h[0] == h[2] && h[0] == h[3] {
        return h[0];
    }
    let a = h[0] + (((h[1] - h[0]) * u) >> 13);
    let b = h[2] + (((h[3] - h[2]) * u) >> 13);
    a + (((b - a) * w) >> 13)
}

/// What is under a wheel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Road,
    Pavement,
    Grass,
    Water,
}
pub fn surface(x: i32, z: i32) -> Surface {
    let Some(t) = tile_at(x, z) else { return Surface::Grass };
    let (u, w) = (x.rem_euclid(TILE) / 32, z.rem_euclid(TILE) / 32);
    let mut s = match GROUND[t] {
        2 | 4 => Surface::Pavement,
        3 => Surface::Water,
        _ => Surface::Grass,
    };
    for p in polys(t) {
        let what = match p.kind & 15 {
            kind::ASPHALT => Surface::Road,
            kind::PAVE => Surface::Pavement,
            _ => continue,
        };
        let v = verts(p);
        let inside = (0..v.len()).all(|i| {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            let (ax, az, bx, bz) = (a[0] as i32, a[1] as i32, b[0] as i32, b[1] as i32);
            (bx - ax) * (w - az) - (bz - az) * (u - ax) >= 0
        });
        if inside {
            s = what;
        }
    }
    s
}

/// The nodes of a lane: x, z and the way from its start, 1/16 m.
fn nodes(e: &Edge) -> &'static [[u16; 3]] {
    &NODES[e.first as usize..e.first as usize + e.n as usize]
}

/// The point `s` (1/256 m) along a lane, and the heading there. Before the start and past the end it goes straight on.
pub fn along(edge: u16, s: i32) -> (i32, i32, i32) {
    let (x, z, dx, dz) = on(edge, s);
    (x, z, heading(dx, dz))
}
/// The point alone: the heading takes several times longer.
pub fn point(edge: u16, s: i32) -> (i32, i32) {
    let (x, z, ..) = on(edge, s);
    (x, z)
}
fn on(edge: u16, s: i32) -> (i32, i32, i32, i32) {
    let n = nodes(&EDGES[edge as usize]);
    let mut i = 1;
    while i + 1 < n.len() && n[i][2] as i32 * 16 <= s {
        i += 1;
    }
    let (a, b) = (n[i - 1], n[i]);
    let (ax, az) = (a[0] as i32 * 16, a[1] as i32 * 16);
    let (dx, dz) = (b[0] as i32 * 16 - ax, b[1] as i32 * 16 - az);
    let len = ((b[2] - a[2]) as i32 * 16).max(1);
    let t = ((s - a[2] as i32 * 16) << 12) / len;
    (ax + ((dx * t) >> 12), az + ((dz * t) >> 12), dx, dz)
}
/// A lane's length, 1/256 m.
pub fn length(edge: u16) -> i32 {
    EDGES[edge as usize].length as i32 * 16
}
/// The lane that goes on in direction `turn` (0 straight, 1 right, 3 left), else straight on, else the first.
pub fn follow(edge: u16, turn: u8) -> u16 {
    let next = EDGES[edge as usize].next;
    let find = |t: u8| next.iter().copied().find(|&n| n != 0xffff && EDGES[n as usize].turn == t);
    find(turn).or(find(0)).unwrap_or(next[0])
}
/// The point `s` along a lane or, past its end, along `next` and the lanes straight on after that.
pub fn ahead(edge: u16, next: u16, s: i32) -> (i32, i32) {
    let (edge, s) = go_on(edge, next, s);
    point(edge, s)
}
/// The heading there.
pub fn heading_ahead(edge: u16, next: u16, s: i32) -> i32 {
    let (edge, s) = go_on(edge, next, s);
    along(edge, s).2
}
fn go_on(mut edge: u16, mut next: u16, mut s: i32) -> (u16, i32) {
    for _ in 0..6 {
        let len = length(edge);
        if s <= len {
            break;
        }
        s -= len;
        edge = next;
        next = follow(edge, 0);
    }
    (edge, s)
}

/// Where a point is on a lane: how far along, how far to the right of it (1/256 m), and the lane's heading there.
#[derive(Clone, Copy, Debug)]
pub struct OnLane {
    pub edge: u16,
    pub along: i32,
    pub right: i32,
    pub heading: i32,
}

/// Where a point lies on one lane, if it does: running roughly along `dir`, at most `reach` to the side.
pub fn on_lane(id: u16, x: i32, z: i32, dir: i32, reach: i32) -> Option<OnLane> {
    let mut best: Option<(i32, OnLane)> = None;
    for w in nodes(&EDGES[id as usize]).windows(2) {
        let (ax, az) = (w[0][0] as i32 * 16, w[0][1] as i32 * 16);
        let (ux, uz) = (w[1][0] as i32 * 16 - ax, w[1][1] as i32 * 16 - az);
        let h = heading(ux, uz);
        let off = wrap(h - dir).abs();
        if off > 0x2000 {
            continue;
        }
        let len = ((w[1][2] - w[0][2]) as i32 * 16).max(1);
        let (dx, dz) = (x - ax, z - az);
        let on = (dx * (ux >> 2) + dz * (uz >> 2)) / len * 4;
        let right = (dx * (uz >> 2) - dz * (ux >> 2)) / len * 4;
        if on < -300 || on > len + 300 || right.abs() > reach {
            continue;
        }
        let score = right.abs() + off / 32;
        if best.is_none_or(|(s, _)| score < s) {
            best = Some((score, OnLane { edge: id, along: w[0][2] as i32 * 16 + on, right, heading: h }));
        }
    }
    best.map(|b| b.1)
}
/// The lane nearest to a point among those running roughly along `dir`, at most `reach` to the side.
pub fn nearest_lane(x: i32, z: i32, dir: i32, reach: i32) -> Option<OnLane> {
    let t = tile_at(x, z)?;
    edges(t).iter().filter_map(|&id| on_lane(id, x, z, dir, reach)).min_by_key(|o| o.right.abs() + wrap(o.heading - dir).abs() / 32)
}
