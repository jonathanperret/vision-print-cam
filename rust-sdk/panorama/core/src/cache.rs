//! The styles, and the masks of all of them, made a little at a time while the camera is used
//! (firmware/cache.h, with a buffer for each mask: the original has room for three to eight).
use crate::Idle;
use crate::engrave::{Cuts, Filter, LATE, LAYERS, MASK_BYTES, Mask, Pen};
use crate::stitch::Panorama;

/// The styles in the order of DOWN, with their number in the original's comparison of 24; `None` is
/// the photo, in greys.
pub const STYLES: [(u32, Option<Cuts>); 9] = [
    (16, cuts(48, 11, 16)),
    (17, cuts(24, 11, 16)),
    (18, cuts(12, 11, 16)),
    (3, cuts(12, 7, 8)),
    (5, cuts(24, 7, 16)),
    (15, cuts(12, 11, 8)),
    (14, cuts(24, 11, 8)),
    (13, cuts(48, 11, 8)),
    (0, None),
];
/// The one a panorama is first shown in.
pub const FIRST_STYLE: usize = 1;
const MASKS: usize = STYLES.len() - 1;

const fn cuts(cap: u32, filter: usize, minimum: usize) -> Option<Cuts> {
    Some(Cuts {
        cap,
        filter,
        minimum,
    })
}
/// Where the edges for this smoothing are.
fn bank(filter: usize) -> usize {
    (filter == 7) as usize
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Idle,
    Extract,
    Ink,
}

pub struct Cache {
    masks: [Mask; MASKS],
    /// The dots of ink of each mask that is finished.
    black: [Option<u32>; MASKS],
    /// The edges for smoothing 11 and 7, and whether they are there; and those being used up.
    edges: [Mask; 2],
    found: [bool; 2],
    left: Mask,
    /// The way the user goes through the styles: whether UP was pressed last.
    pub upwards: bool,
    /// The masks being made: their styles, the shortest chain, how far.
    batch: [usize; LAYERS],
    layers: usize,
    minimum: usize,
    pass: Pass,
    x: usize,
    /// Started while the camera was live.
    pub live: bool,
    filter: Filter,
    pen: Pen,
}

impl Cache {
    pub const fn new() -> Cache {
        Cache {
            masks: [[0; MASK_BYTES]; MASKS],
            black: [None; MASKS],
            edges: [[0; MASK_BYTES]; 2],
            found: [false; 2],
            left: [0; MASK_BYTES],
            upwards: false,
            batch: [0; LAYERS],
            layers: 0,
            minimum: 0,
            pass: Pass::Idle,
            x: 0,
            live: false,
            filter: Filter::new(),
            pen: Pen::new(),
        }
    }

    fn reset(&mut self) {
        (self.black, self.found) = ([None; MASKS], [false; 2]);
        (self.upwards, self.pass, self.live) = (false, Pass::Idle, false);
    }

    /// The mask of a style and its dots of ink, if it is finished.
    pub fn get(&self, style: usize) -> Option<(&Mask, u32)> {
        Some((self.masks.get(style)?, self.black[style]?))
    }
    pub fn busy(&self) -> bool {
        self.pass != Pass::Idle
    }
    /// Whether this style is being made.
    pub fn in_batch(&self, style: usize) -> bool {
        self.busy() && self.batch[..self.layers].contains(&style)
    }

    /// Chooses what to make: the style shown, then its neighbours, first the way the user goes,
    /// and with the first that is missing all those that share its edges. False if there is
    /// nothing left.
    pub fn start(&mut self, style: usize) -> bool {
        let count = STYLES.len();
        let order = (0..count).map(|i| {
            let d = i.div_ceil(2);
            if (i % 2 == 1) != self.upwards {
                (style + d) % count
            } else {
                (style + count - d) % count
            }
        });
        let mut first = None;
        self.layers = 0;
        for s in order {
            let Some(cuts) = STYLES[s].1.filter(|_| self.black[s].is_none()) else {
                continue;
            };
            let filter = *first.get_or_insert(cuts.filter);
            if cuts.filter != filter || self.layers == LAYERS {
                continue;
            }
            self.minimum = if self.layers == 0 {
                cuts.minimum
            } else {
                self.minimum.min(cuts.minimum)
            };
            self.batch[self.layers] = s;
            self.layers += 1;
        }
        let Some(filter) = first else { return false };
        self.x = 0;
        self.pass = if self.found[bank(filter)] {
            Pass::Ink
        } else {
            Pass::Extract
        };
        true
    }

    /// After every change of the panorama: what was made is of no use, and the style is begun again
    /// while the camera is live, if there is something to preview.
    pub fn warm(&mut self, p: &Panorama, style: usize) {
        self.live = false;
        if p.n < 2 || STYLES[style].1.is_none() {
            return;
        }
        self.reset();
        self.live = true;
        self.start(style);
    }
    /// The preview opens: goes on with what was begun, if anything was.
    pub fn open(&mut self) {
        if !self.live {
            self.reset();
        }
        self.live = false;
    }

    /// A few columns more.
    pub fn step(&mut self, p: &Panorama, idle: Idle) {
        let batch = &self.batch[..self.layers];
        let Some(cuts) = batch.first().and_then(|&s| STYLES[s].1) else {
            return;
        };
        let (from, edges) = (self.x, bank(cuts.filter));
        let end = from + if self.live { 2 } else { 8 };
        match self.pass {
            Pass::Idle => {}
            Pass::Extract => {
                let last = p.length + LATE;
                self.x = end.min(last);
                self.filter
                    .extract(p, &mut self.edges[edges], cuts.filter, from..self.x, idle);
                if self.x == last {
                    self.found[edges] = true;
                    (self.x, self.pass) = (0, Pass::Ink);
                }
            }
            Pass::Ink => {
                let cuts_of = |s: usize| STYLES[s].1.unwrap_or(cuts);
                if from == 0 {
                    let bytes = (p.length * p.span()).div_ceil(8);
                    self.left[..bytes].copy_from_slice(&self.edges[edges][..bytes]);
                    self.pen.begin(p);
                    for (n, &s) in batch.iter().enumerate() {
                        self.pen.layer(p, n, cuts_of(s), &mut self.masks[s]);
                    }
                }
                let last = 2 * p.length;
                self.x = end.min(last);
                let steps = from..self.x;
                let (left, masks) = (&mut self.left, &mut self.masks);
                self.pen
                    .ink(p, left, masks, batch, self.minimum, steps, idle);
                if self.x == last {
                    for (n, &s) in batch.iter().enumerate() {
                        self.black[s] = Some(self.pen.black(p, n, cuts_of(s).cap));
                    }
                    self.pass = Pass::Idle;
                }
            }
        }
    }

    /// The same in the preview, where there is always something to make.
    pub fn prefetch(&mut self, p: &Panorama, style: usize, idle: Idle) {
        if self.busy() || self.start(style) {
            self.step(p, idle);
        }
    }
}
impl Default for Cache {
    fn default() -> Self {
        Self::new()
    }
}
