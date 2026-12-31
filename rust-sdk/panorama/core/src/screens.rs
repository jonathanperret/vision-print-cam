//! The screens (firmware/app.h; printer-cam-lib's include/print_alert.h and panel.h).
use crate::Idle;
use crate::alert::{Action, Issue, Job, Outcome};
use crate::cache::STYLES;
use crate::engrave::Mask;
use crate::guide::{guide_direction, guide_offset, guide_steps};
use crate::lcd::{CYAN, INK, KeyIcon, Line, MINT, PULSE, Screen, WHITE, WIDTH, grey, width};
use crate::raster::{self, FEED};
use crate::stitch::{Dir, LIMIT, Match, PIX, Panorama, Status, Work};

/// The place of the preview's picture.
const PREVIEW_TOP: i32 = 46;
const PREVIEW_H: i32 = 144;
const PREVIEW_W: i32 = 308;

/// The live view.
pub struct View<'a> {
    pub pan: &'a Panorama,
    pub work: &'a Work,
    /// The picture, along the sweep.
    pub sample: &'a [u8; PIX],
    pub found: Match,
    /// It is frozen, waiting for a yes.
    pub held: bool,
    pub ms: u32,
}

/// The preview.
pub struct Review<'a> {
    pub pan: &'a Panorama,
    /// Of [`STYLES`], and its mask and dots of ink if they are made.
    pub style: usize,
    pub mask: Option<(&'a Mask, u32)>,
    /// The shot shown, from 1; 0 for all.
    pub detail: usize,
    pub printed: bool,
}

/// Whether the whole panorama would be too thin on the screen in one piece: it is first shown shot
/// by shot.
pub fn long_strip(p: &Panorama) -> bool {
    let room = if p.dir.vertical() {
        PREVIEW_H
    } else {
        PREVIEW_W
    } as usize;
    room * p.span() < 88 * p.length
}

/// Ink in tenths of a percent.
pub fn coverage(p: &Panorama, black: u32) -> u32 {
    let dots = raster::rows(p) * raster::HEAD_DOTS as u32;
    (black * 1000 + dots / 2) / dots
}

fn step(dir: Dir) -> (i32, i32) {
    match dir {
        Dir::Right => (1, 0),
        Dir::Down => (0, 1),
        Dir::Left => (-1, 0),
        Dir::Up => (0, -1),
    }
}

impl Screen<'_> {
    fn arrow(&mut self, x: i32, y: i32, dir: Dir, colour: u8) {
        let (dx, dy) = step(dir);
        for i in -10..=10 {
            let r = if i >= 2 { 10 - i } else { 2 };
            for j in -r..=r {
                self.rect(x + dx * i - dy * j, y + dy * i + dx * j, 2, 2, colour);
            }
        }
    }

    /// Both margins: where to move the camera, a light going that way; more chevrons for a longer
    /// way, a whole arrow while it is not known, a check when there is nothing more to do.
    fn side_cues(&mut self, aim: Dir, steps: u32, locked: bool, ms: u32) {
        let (dx, dy) = step(aim);
        let steps = steps as i32;
        let period = match steps {
            3 => 720,
            2 => 880,
            _ => 1120,
        };
        let phase = ((ms % period) * 48 / period) as i32;
        let sweep = phase - 24;
        let glide = match steps {
            1 => 2 * (phase / 7) - 6,
            2 => 2 * (phase / 10) - 4,
            _ => 0,
        };
        for x in [20, 300] {
            if locked {
                for i in 0..5 {
                    self.rect(x - 14 + 2 * i, 106 + 2 * i, 6, 6, MINT);
                }
                for i in 0..10 {
                    self.rect(x - 6 + 2 * i, 114 - 2 * i, 6, 6, MINT);
                }
                continue;
            }
            if steps == 0 {
                self.arrow(x, 108, aim, CYAN);
                for j in (-16..=-4).step_by(2) {
                    let glow = (7 - (2 * j + 20 - sweep).abs() / 2).clamp(0, 7);
                    self.rect(x + dx * j - 2, 108 + dy * j - 2, 4, 4, PULSE + glow as u8);
                }
                continue;
            }
            for i in 0..steps {
                let mid = (i * 2 - steps + 1) * 5 + glide;
                for j in -5i32..=5 {
                    let u = mid + if steps == 2 { 5 } else { 4 } - 2 * j.abs();
                    let least = if i == steps - 1 { 4 } else { 2 };
                    let glow = (7 - (u - sweep).abs() / 2).clamp(least, 7);
                    let (cx, cy) = (x + dx * u - dy * j * 2, 106 + dy * u + dx * j * 2);
                    self.rect(cx - 2, cy, 4, 4, PULSE + glow as u8);
                }
            }
        }
    }

    fn length(&self, p: &Panorama) -> Line {
        let mm = raster::millimetres(raster::rows(p), FEED);
        Line::new(format_args!("~{}{}{}CM", mm / 10, self.mark(), mm % 10))
    }

    fn heading(&mut self, v: &View) {
        self.icon(5, 1, KeyIcon::Mode);
        self.label(31, 3, self.t("EN", "FR"), CYAN);
        let n = v.pan.n;
        let aim = if n > 0 {
            guide_direction(v.pan, v.found)
        } else {
            v.pan.dir
        };
        self.arrow(118, 9, aim, CYAN);
        if n >= 2 {
            self.label(140, 3, self.length(v.pan).as_str(), WHITE);
        } else {
            let names = [
                ("DROITE", "RIGHT"),
                ("BAS", "DOWN"),
                ("GAUCHE", "LEFT"),
                ("HAUT", "UP"),
            ];
            let (french, english) = names[aim as usize];
            self.label(140, 3, self.t(french, english), WHITE);
        }
        self.label(
            256,
            3,
            Line::new(format_args!("{n}/{LIMIT}")).as_str(),
            MINT,
        );
    }

    /// Blue stays, green moves with the camera.
    fn guide_ticks(&mut self, v: &View, line: i32) {
        let vertical = v.pan.dir.vertical();
        let sign = if v.pan.dir.backwards() { -1 } else { 1 };
        for live in [false, true] {
            let mut cross = if vertical { 160 } else { 108 };
            if live {
                cross += 2 * guide_offset(v.pan, v.found);
            }
            let start = line + if (sign > 0) == live { 2 } else { -20 };
            for edge in [2, 0] {
                let colour = match (edge, live) {
                    (2, _) => INK,
                    (_, true) => MINT,
                    _ => CYAN,
                };
                let (along, across) = (18 + 2 * edge, 4 + 2 * edge);
                if vertical {
                    self.rect(cross - 2 - edge, start - edge, across, along, colour);
                } else {
                    self.rect(start - edge, cross - 2 - edge, along, across, colour);
                }
            }
        }
    }

    /// The camera's picture, 240 x 180; with `split`, the end of the last shot over its first 40 %.
    fn picture(&mut self, v: &View, split: bool, idle: Idle) {
        let p = v.pan;
        let kept = if split { p.w * 2 / 5 } else { 0 };
        let shift = p.w * 3 / 5;
        // where a place of the screen is in a shot along the sweep (u), and across it
        let vertical = p.dir.vertical();
        let along = |x: usize| {
            let u = (4 * x + 2) / 3;
            if p.dir.backwards() { p.w - 1 - u } else { u }
        };
        let across = |x: usize| (4 * x + 2) / 3 * p.w;
        let columns: [u32; 240] =
            core::array::from_fn(|x| (if vertical { across(x) } else { along(x) }) as u32);
        let kept_columns = if vertical { 0 } else { kept };
        for y in 0..180 {
            let from = if vertical { along(y) } else { across(y) };
            let kept_row = vertical && from < kept;
            let row = &mut self.px[(18 + y) * WIDTH + 40..][..240];
            for (to, &column) in row.iter_mut().zip(&columns) {
                let column = column as usize;
                *to = grey(if kept_row || column < kept_columns {
                    v.work.previous[from + column + shift]
                } else {
                    v.sample[from + column]
                });
            }
            if y & 31 == 0 {
                idle();
            }
        }
    }

    pub fn viewfinder(&mut self, v: &View, idle: Idle) {
        let (p, n) = (v.pan, v.pan.n);
        self.fill(INK);
        self.picture(v, n > 0 && !v.held, idle);
        if v.held {
            let shot = n + 1;
            let line = if self.french {
                Line::new(format_args!("VUE {shot} EN ATTENTE"))
            } else {
                Line::new(format_args!("SHOT {shot} FROZEN"))
            };
            self.center(2, line.as_str(), MINT);
            self.side_cues(p.dir, 0, true, 0);
            self.action(KeyIcon::Shutter, self.t("GARDER", "KEEP"));
            self.action(KeyIcon::Back, self.t("REFAIRE", "RETAKE"));
            return;
        }
        self.heading(v);
        if n == 0 {
            self.action(KeyIcon::Up, self.t("SENS", "DIRECTION"));
            self.action(KeyIcon::Shutter, self.t("D@MARRER", "START"));
            return;
        }
        self.action(KeyIcon::Back, self.t("ANNULER VUE", "UNDO SHOT"));
        if n >= 2 {
            self.action(KeyIcon::Print, self.t("APER#U", "PREVIEW"));
        }
        let aim = guide_direction(p, v.found);
        let locked = v.found.status == Status::Lock;
        let colour = if locked { MINT } else { CYAN };
        let line = match p.dir {
            Dir::Right => 40 + 96,
            Dir::Down => 18 + 72,
            Dir::Left => 40 + 144,
            Dir::Up => 18 + 108,
        };
        if p.dir.vertical() {
            self.rect(32, line - 1, 256, 2, colour);
        } else {
            self.rect(line - 1, 18, 2, 180, colour);
        }
        if v.found.status != Status::Search {
            self.guide_ticks(v, line);
        }
        let shutter = if locked {
            self.t("AJOUTER", "ADD SHOT")
        } else {
            self.t("PRENDRE", "TAKE NOW")
        };
        self.action(KeyIcon::Shutter, shutter);
        let text = match aim {
            _ if locked => self.t("ALIGN@", "ALIGNED"),
            Dir::Right => self.t("DROITE", "MOVE RIGHT"),
            Dir::Down => self.t("DESCENDEZ", "MOVE DOWN"),
            Dir::Left => self.t("GAUCHE", "MOVE LEFT"),
            Dir::Up => self.t("MONTEZ", "MOVE UP"),
        };
        self.label(5, 200, text, colour);
        self.side_cues(aim, guide_steps(p, v.found, aim), locked, v.ms);
    }

    /// A stretch of the panorama, `len` columns from `begin`, in w x h pixels.
    fn slice(&mut self, r: &Review, (begin, len): (usize, usize), at: [i32; 4], idle: Idle) {
        let (vertical, span) = (r.pan.dir.vertical(), r.pan.span());
        let [left, top, w, h] = at;
        self.rect(left - 1, top - 1, w + 2, h + 2, WHITE);
        let (left, top, w, h) = (left as usize, top as usize, w as usize, h as usize);
        let (full_w, full_h) = if vertical { (span, len) } else { (len, span) };
        for y in 0..h {
            let (y1, y2) = (y * full_h / h, (y + 1) * full_h / h);
            let mut x2 = 0;
            for x in 0..w {
                let x1 = x2;
                x2 = (x + 1) * full_w / w;
                let luma = if let Some((mask, _)) = r.mask {
                    let (us, vs) = if vertical {
                        (y1..y2, x1..x2)
                    } else {
                        (x1..x2, y1..y2)
                    };
                    let mut hits = 0;
                    for u in us {
                        let bit = (begin + u) * span;
                        for bit in bit + vs.start..bit + vs.end {
                            hits += (mask[bit >> 3] >> (bit & 7) & 1) as i32;
                        }
                    }
                    // thin lines are drawn darker when they are reduced, on the screen only
                    let area = ((x2 - x1) * (y2 - y1)) as i32;
                    let contrast = if area >= 9 { 380 } else { 255 };
                    (255 - (hits * contrast + area / 2) / area).clamp(0, 255)
                } else {
                    let (sx, sy) = ((x1 + x2) / 2, (y1 + y2) / 2);
                    let (u, v) = if vertical { (sy, sx) } else { (sx, sy) };
                    r.pan.sample(begin + u, v)
                };
                self.px[(top + y) * WIDTH + left + x] = grey(luma as u8);
            }
            if y & 7 == 0 {
                idle();
            }
        }
    }

    fn preview(&mut self, r: &Review, idle: Idle) {
        let p = r.pan;
        let (vertical, span) = (p.dir.vertical(), p.span());
        let (across, along) = if vertical {
            (PREVIEW_W, PREVIEW_H)
        } else {
            (PREVIEW_H, PREVIEW_W)
        };
        let (mut begin, mut len) = (0, p.length);
        let shot = r.detail.checked_sub(1).map(|n| p.tiles[n].u as usize);
        if let Some(u) = shot {
            len = p.w;
            begin = if p.dir.backwards() {
                p.length - len - u
            } else {
                u
            };
        }
        // in as many pieces, one after the other, as show it the largest
        let most = if shot.is_none() && long_strip(p) {
            7
        } else {
            1
        };
        let (mut n, mut scale) = (1, 0);
        for i in 1..=most {
            let room = (across + 6) / i - 6;
            let piece = (len as i32 + i - 1) / i;
            let size = (along * span as i32 / piece).clamp(1, room);
            if size > scale {
                (scale, n) = (size, i);
            }
        }
        let offset = (across + 6 - n * (scale + 6)) / 2;
        for i in 0..n {
            let start = i as usize * len / n as usize;
            let size = (i as usize + 1) * len / n as usize - start;
            let long = ((size * scale as usize + span / 2) / span).clamp(1, along as usize) as i32;
            let (a, b) = (offset + i * (scale + 6), (along - long) / 2);
            let at = if vertical {
                [6 + a, PREVIEW_TOP + b, scale, long]
            } else {
                [6 + b, PREVIEW_TOP + a, long, scale]
            };
            self.slice(r, (begin + start, size), at, idle);
        }
        if let Some(u) = shot {
            let part = |v: usize| (PREVIEW_W as usize * v / p.length) as i32;
            self.rect(6, 41, PREVIEW_W, 2, grey(85));
            self.rect(6 + part(u), 41, part(p.w), 2, CYAN);
        }
    }

    /// `ink`: in tenths of a percent, when it is known.
    fn style_header(&mut self, r: &Review, ink: Option<u32>) {
        let mark = self.mark();
        let right = |text: &Line| 317 - width(text.as_str());
        if let Some(cuts) = STYLES[r.style].1 {
            self.label(3, 4, self.t("ENCRE", "INK"), MINT);
            let ink = match ink {
                None => Line::new(format_args!("...")),
                Some(ink) => Line::new(format_args!("{}{mark}{}%", ink / 10, ink % 10)),
            };
            self.label(129 - width(ink.as_str()), 4, ink.as_str(), MINT);
            self.label(136, 4, "MAX", WHITE);
            self.label(
                177,
                4,
                Line::new(format_args!("{}%", cuts.cap)).as_str(),
                MINT,
            );
            let text = self.t("LISSAGE", "SMOOTH");
            self.label(
                3,
                23,
                Line::new(format_args!("{text} {}", cuts.filter)).as_str(),
                WHITE,
            );
            let text = self.t("TRAIT MIN", "MIN STROKE");
            let least = Line::new(format_args!("{text} {}", cuts.minimum));
            self.label(right(&least), 23, least.as_str(), WHITE);
        } else {
            self.label(3, 4, "PHOTO", MINT);
            self.label(3, 23, self.t("NIVEAUX DE GRIS", "GRAYSCALE"), WHITE);
        }
        let length = self.length(r.pan);
        self.label(right(&length), 4, length.as_str(), CYAN);
    }

    /// The preview, or that its style is being made.
    pub fn review(&mut self, r: &Review, idle: Idle) {
        self.fill(INK);
        self.action(KeyIcon::Up, "STYLE");
        self.action(KeyIcon::Back, self.t("NOUV. PANO", "NEW PANO"));
        if r.detail > 0 {
            let text = self.t("VUE", "VIEW");
            let line = Line::new(format_args!("{text} {}/{}", r.detail, r.pan.n));
            self.action(KeyIcon::Shutter, line.as_str());
        } else {
            self.action(KeyIcon::Shutter, self.t("VUE ENTI^RE", "FULL VIEW"));
        }
        if STYLES[r.style].1.is_some() && r.mask.is_none() {
            self.style_header(r, None);
            self.center(
                112,
                self.t("TRAC@ DES CONTOURS...", "TRACING CONTOURS..."),
                CYAN,
            );
            return;
        }
        self.style_header(r, r.mask.map(|(_, black)| coverage(r.pan, black)));
        self.preview(r, idle);
        let text = if r.printed {
            self.t("R@IMPRIMER", "REPRINT")
        } else {
            self.t("IMPRIMER", "PRINT")
        };
        self.action(KeyIcon::Print, text);
    }

    /// Why a print stopped or did not start, and what can be done; `ready`: it can be now.
    pub fn print_alert(&mut self, job: &Job, issue: Issue, action: Action, ready: bool) {
        use Outcome::*;
        let stop = self.t("SUSPENDEZ LES TIRAGES", "STOP PRINTING");
        let restart = self.t("RED@MARREZ LA CAM@RA", "RESTART THE CAMERA");
        let (why, tip) = match (issue, job.outcome) {
            (Issue::Dark, _) | (_, RefusedPage) => (
                self.t("IMAGE TROP SOMBRE", "IMAGE TOO DARK"),
                self.t("@CLAIREZ DAVANTAGE", "ADD MORE LIGHT"),
            ),
            (Issue::Layout, _) => (
                self.t("IMAGE TRONQU@E", "IMAGE INCOMPLETE"),
                self.t("REPRENEZ LA PHOTO", "RETAKE THE PHOTO"),
            ),
            (Issue::Busy, _) => (
                self.t("IMPRIMANTE OCCUP@E", "PRINTER BUSY"),
                self.t("PATIENTEZ UN INSTANT", "WAIT A MOMENT"),
            ),
            (Issue::Count, _) => (self.t("TIRAGE INCOMPLET", "PRINT COUNT ERROR"), restart),
            (Issue::Feed, _) => (self.t("AVANCE INSUFFISANTE", "FEED COUNT ERROR"), restart),
            (Issue::Driver, RefusedNoPaper | PaperOut) => (
                self.t("PAS DE PAPIER", "OUT OF PAPER"),
                if action == Action::NewRoll {
                    self.t("CHANGEZ LE ROULEAU", "REPLACE THE ROLL")
                } else {
                    self.t("V@RIFIEZ LE ROULEAU", "CHECK THE ROLL")
                },
            ),
            (Issue::Driver, RefusedHot | StoppedHot) => (
                self.t("TROP CHAUD", "PRINTER TOO HOT"),
                self.t("LAISSEZ REFROIDIR", "LET IT COOL DOWN"),
            ),
            (Issue::Driver, RefusedThermistor | StoppedThermistor) => {
                (self.t("ERREUR DE SONDE", "TEMPERATURE SENSOR"), stop)
            }
            (Issue::Driver, StoppedStrobe) => {
                (self.t("CHAUFFE INTERROMPUE", "HEATING STOPPED"), stop)
            }
            _ => (
                self.t("IMPRIMANTE INDISPONIBLE", "PRINTER NOT READY"),
                restart,
            ),
        };
        self.fill(INK);
        let phase = if job.printed == job.asked && job.fed < job.asked_feed {
            self.t("AVANCE INTERROMPUE", "FEED STOPPED")
        } else if job.pulses > 0 || job.printed > 0 {
            self.t("TIRAGE INTERROMPU", "PRINT STOPPED")
        } else {
            self.t("TIRAGE REFUS@", "PRINT REFUSED")
        };
        self.center(9, phase, CYAN);
        self.center(37, why, MINT);
        self.center(60, tip, WHITE);
        self.rect(12, 84, 296, 2, CYAN);
        let of = self.t("SUR", "OF");
        let rows = self.t("LIGNES", "ROWS");
        let line = Line::new(format_args!("{rows} {} {of} {}", job.printed, job.asked));
        self.label(12, 96, line.as_str(), WHITE);
        let feed = self.t("AVANCE", "FEED");
        let line = Line::new(format_args!("{feed} {} {of} {}", job.fed, job.asked_feed));
        self.label(12, 119, line.as_str(), WHITE);
        let code = if issue == Issue::Driver {
            job.outcome as u32
        } else {
            20 + issue as u32
        };
        let line = Line::new(format_args!("ADC {}    E{code}", job.thermistor));
        self.label(12, 142, line.as_str(), CYAN);
        let verb = match action {
            Action::CloseOnly => None,
            Action::FinishRows => Some(self.t("FINIR LE TIRAGE", "FINISH PRINT")),
            Action::FinishFeed => Some(self.t("FINIR L'AVANCE", "FINISH FEED")),
            Action::NewRoll => Some(self.t("R@IMPRIMER LA PHOTO", "REPRINT PHOTO")),
            Action::TryFirst => Some(self.t("R@ESSAYER", "TRY AGAIN")),
        };
        match verb {
            Some(_) if !ready => self.center(174, self.t("PATIENTEZ...", "PLEASE WAIT..."), CYAN),
            Some(verb) => self.action(KeyIcon::Print, verb),
            None => {}
        }
        self.action(KeyIcon::Back, self.t("FERMER L'ALERTE", "DISMISS ALERT"));
    }

    /// The camera's sensor does not work: what is known of it, a line in every other row from the
    /// third.
    pub fn sensor_problem(&mut self, build: &str, lines: [&str; 2]) {
        self.fill(INK);
        self.label(
            5,
            8,
            Line::new(format_args!("BUILD {build:.16}")).as_str(),
            WHITE,
        );
        self.label(5, 8 + 21 * 2, "SENSOR 0: NO PICTURE", WHITE);
        self.label(5, 8 + 21 * 4, lines[0], WHITE);
        self.label(5, 8 + 21 * 5, lines[1], WHITE);
        self.action(KeyIcon::Shutter, self.t("R@ESSAYER", "RETRY"));
        self.icon(180, 219, KeyIcon::Power);
        self.label(206, 221, "1 S", WHITE);
    }
}
