//! The six later plans drawn in filaments, ported from `core/anatomy.h`. The first six are in `hunt.rs`.
use crate::hunt::{Arc, Engine, Pt, cubic, lerp, plus, wave};

impl Engine {
    fn polar(&self, t: i32, rx: i32, ry: i32) -> Pt {
        self.local(wave(t + 64) * rx / 256, wave(t) * ry / 256)
    }
    /// The two opposite edges of a membrane between two points.
    fn membrane(&mut self, a: Pt, d: Pt, x: i32, y: i32, count: i32) {
        let p = lerp(a, d, 75);
        let q = lerp(a, d, 181);
        for sign in [-1, 1] {
            let side = self.delta(x * sign, y * sign);
            self.ribbon(a, plus(p, side), plus(q, side), d, count, 5, 85);
        }
    }

    /// A hollow ring of scalloped lobes, with long and short feelers.
    pub(crate) fn corona(&mut self, src: &[u8]) {
        let n = 8 + self.growth + self.trait_(3, 2);
        let r = 43 + self.trait_(1, 9);
        let h = 38 + self.trait_(2, 7);
        for i in 0..n {
            let t = i * 256 / n;
            let u = (i + 1) * 256 / n;
            let m = (t + u) / 2;
            let a = self.polar(t, r, h);
            let d = self.polar(u, r, h);
            let (b, c) = (self.polar(t + 3, r + 33, h + 28), self.polar(u - 3, r + 33, h + 28));
            self.ribbon(a, b, c, d, 4, 8, 90);
            let (b, c) = (self.polar(t + 6, r - 12, h - 10), self.polar(u - 6, r - 12, h - 10));
            self.thread(a, b, c, d, 19, 250);
            let length = (if i % 2 != 0 { 78 } else { 106 }) + self.trait_(0, 12);
            let end = self.pin(src, wave(m + 64) * length / 256, wave(m) * length * 4 / 1280, 12);
            let (b, c) = (self.polar(t + 14, r + 14, h + 14), self.polar(m - 9, 77, 65));
            self.ribbon(a, b, c, end, 3, 7, -90);
        }
    }

    /// A narrow hanging body on angular legs, each foot seeking an edge.
    pub(crate) fn strider(&mut self, src: &[u8]) {
        let reach = 96 + self.trait_(0, 15);
        let rise = 45 + self.trait_(3, 18);
        let head = self.local(-37, -6);
        let tail = self.local(32, 4);
        self.membrane(head, tail, -3, 19, 6);
        for s in [-1, 1] {
            for i in 0..3 + self.growth / 2 {
                let x = s * (25 + i * 24);
                let y = -rise + 18 * i;
                let hip = lerp(head, tail, 128 + s * (24 + i * 29));
                let knee = self.local(x, y);
                let foot = self.pin(src, s * (reach - 52 + i * 33), 76 - i * 22 + self.trait_(1, 14), 14);
                self.membrane(hip, knee, 6 * s, 3, 2);
                let (b, c) = (plus(knee, self.delta(s * 14, 17)), plus(foot, self.delta(-s * 14, -39)));
                self.ribbon(knee, b, c, foot, 3, 7, 48);
                let (b, c, d) = (self.local(x - s * 16, y + 4), self.local(x + 10 * s, y - 1), self.local(x + 4 * s, y - 9));
                self.thread(knee, b, c, d, 22, 244);
            }
            let (b, c) = (self.local(-66, -27), self.local(-44 + s * 22, -64));
            let d = self.pin(src, -62 + s * 33, -72, 10);
            self.ribbon(head, b, c, d, 3, 9, -108);
        }
    }

    /// Hollow bladders budding off one winding stem, a smaller germ in each.
    pub(crate) fn colony(&mut self, src: &[u8]) {
        let n = 5 + self.growth + self.trait_(3, 1);
        let bow = 32 + self.trait_(0, 22);
        let a = self.pin(src, -109, 30, 16);
        let (b, c) = (self.local(-45, -bow), self.local(31, bow));
        let d = self.pin(src, 104, -30, 16);
        let stem = Arc { a, b, c, d, width: 0, opacity: 0 };
        self.ribbon(a, b, c, d, 5, 11, -83);
        for i in 0..n {
            let s = if i % 2 != 0 { -1 } else { 1 };
            let t = 32 + 192 * i / (n - 1);
            let node = cubic(&stem, t);
            let r = 12 + wave(39 * i + self.field.phase) * 6 / 256 + self.trait_(1, 3);
            let tilt = self.trait_(2, 14) + i * 4 - 8;
            let neck = plus(node, self.delta(tilt / 2, s * 14));
            let tip = plus(neck, self.delta(tilt, s * (r * 2 + 9)));
            let c = plus(neck, self.delta(-6, 0));
            self.ribbon(node, node, c, neck, 2, 4, 58);
            self.membrane(neck, tip, r * 3 / 2, -s * tilt / 2, 4);
            let seed = lerp(neck, tip, 121);
            self.membrane(lerp(neck, tip, 42), seed, r / 2, 0, 2);
            let end = self.pin(src, (i * 160 / (n - 1)) - 80 + tilt, s * (62 + r), 12);
            let b = plus(tip, self.delta(16, s * 10));
            self.thread(tip, b, lerp(tip, end, 185), end, 12, 212);
        }
    }

    fn rail(&self, i: i32, n: i32, s: i32) -> Pt {
        let t = 256 * i / n;
        let spread = wave(t + self.trait_(1, 22)) * (52 + self.trait_(3, 14)) / 256;
        self.local(-108 + 216 * i / n + s * wave(t + 64) * 9 / 256, s * spread + wave(2 * t + self.field.phase) * 13 / 256)
    }
    /// Two facing rails and a ladder that twists between them.
    pub(crate) fn loom(&mut self, src: &[u8]) {
        let n = 16 + self.growth * 3 + self.trait_(2, 4);
        let first = self.pin(src, -109, -38, 13);
        let mut a = [first, self.pin(src, -96, 33, 13)];
        for i in 1..=n {
            let mut b = [Pt::default(); 2];
            for k in 0..2 {
                let s = 2 * k as i32 - 1;
                b[k] = if i == n { self.pin(src, 106, s * 43, 15) } else { self.rail(i, n, s) };
                let mid = lerp(a[k], b[k], 128);
                self.thread(a[k], lerp(a[k], mid, 175), lerp(mid, b[k], 80), b[k], 27, 255);
                let d = self.delta(3, s * 7);
                self.thread(a[k], plus(mid, d), plus(b[k], d), b[k], 11, 224);
            }
            let mid = lerp(a[0], b[1], 128);
            let (m, l) = (plus(mid, self.delta(-12, -7)), plus(mid, self.delta(12, 7)));
            self.thread(a[0], m, l, b[1], 16, 230);
            self.thread(a[1], lerp(a[1], b[0], 83), lerp(a[1], b[0], 173), b[0], 9, 190);
            a = b;
        }
    }

    /// Two curved jaws with teeth that grow inwards.
    pub(crate) fn baleen(&mut self, src: &[u8]) {
        let hinge = self.pin(src, -102, 1, 16);
        let gape = 46 + self.growth * 6 + self.trait_(2, 19);
        for s in [-1, 1] {
            let tip = self.pin(src, 94, s * gape, 16);
            let arc = Arc { a: hinge, b: self.local(-75, s * 93), c: self.local(34, s * (99 + self.trait_(3, 17))), d: tip, width: 0, opacity: 0 };
            self.ribbon(hinge, arc.b, arc.c, tip, 7, 17, 88);
            let n = self.many(19);
            for i in 0..n {
                let t = 39 + 209 * i / n;
                let a = cubic(&arc, t);
                let length = (32 + self.trait_(0, 9)) * wave(t / 2) / 256 + 9;
                let b = plus(a, self.delta(-3, -s * length / 2));
                let c = plus(a, self.delta(9, -s * length));
                let end = plus(a, self.delta(17 + i / 2, -s * length));
                self.thread(a, b, c, end, 15, 245);
                let b = plus(b, self.delta(7, 0));
                self.thread(a, b, c, end, 8, 177);
            }
            let (b, c) = (self.local(-94, -s * 65), self.local(-61, s * 27));
            let d = self.pin(src, -48, s * 61, 10);
            self.ribbon(hinge, b, c, d, 3, 10, -55);
        }
    }

    /// Overlapping shields with paired blades, and a forked tail.
    pub(crate) fn carapace(&mut self, src: &[u8]) {
        let n = 7 + self.growth + self.trait_(1, 2);
        let sway = 21 + self.trait_(3, 14);
        let front = self.local(-90, 0);
        let mut base = front;
        for i in 0..n {
            let t = (i + 1) * 256 / n;
            let x = -90 + 165 * (i + 1) / n;
            let y = wave(t) * sway / 256;
            let r = 11 + wave(21 + t * 3 / 8) * (32 + self.trait_(2, 11)) / 256;
            let next = self.local(x, y);
            for s in [-1, 1] {
                let lip = self.local(x - 4, y + s * r);
                let aft = self.local(x + 17, y + s * r * 3 / 4);
                let b = self.local(x - 19, y + s * r);
                self.ribbon(base, b, aft, next, 3, 9, 57);
                let d = self.local(x + 10, y);
                self.thread(base, lip, aft, d, 18, 240);
                let oar = self.local(x + 22, y + s * (r + 15));
                let c = plus(oar, self.delta(-18, s * 6));
                self.thread(lerp(base, lip, 175), lip, c, oar, 13, 220);
            }
            base = next;
        }
        for s in [-1, 1] {
            let (b, c) = (self.local(-118, -16 * s), self.local(-62, -54 * s));
            let d = self.pin(src, -95, -66 * s, 14);
            self.ribbon(front, b, c, d, 3, 9, 60);
            let (b, c) = (self.local(103, 14 * s), self.local(82, 51 * s));
            let d = self.pin(src, 114, 39 * s, 15);
            self.ribbon(base, b, c, d, 5, 14, 105);
        }
    }
}
