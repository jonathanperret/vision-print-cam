//! The screens (`firmware/app.h`, `firmware/guarded_print.h`, and printer-cam-lib's
//! `print_alert.h`), in French or in English.
use crate::Poll;
use crate::compose::{Mode, Portrait, SIZE, sample};
use crate::lcd::{
    CYAN, HEIGHT, INK, Icon, Line, MINT, Screen, WHITE, WIDTH, action, center, fill, icon, label,
};
use crate::paper::{Issue, Job, LINES, Outcome, Retry};
use crate::tracker::{Picture, Track};

macro_rules! line {
    ($($text:tt)*) => { Line::of(format_args!($($text)*)) };
}

/// The language of the screens.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct French(pub bool);
impl French {
    pub fn or<'a>(self, french: &'a str, english: &'a str) -> &'a str {
        if self.0 { french } else { english }
    }
}

fn clear(d: &mut Screen) {
    d.fill(INK);
}

/// One line on an empty screen.
pub fn notice(d: &mut Screen, text: &str) {
    clear(d);
    center(d, 112, text, MINT);
}

/// The oval around the face, or where one is wanted.
fn oval(d: &mut Screen, track: &Track, colour: u16) {
    let e = &track.eyes;
    let (apart, cx, cy) = if e.confidence != 0 {
        let apart = e.rx - e.lx;
        (apart, (e.rx + e.lx) / 2, (e.ry + e.ly) / 2 + apart / 3)
    } else {
        (66, 160, 120)
    };
    let (rx, ry) = (apart * 11 / 10, apart * 7 / 5);
    let (a, b) = (rx * rx, ry * ry);
    let (mut x, mut y) = (rx, 0);
    while y <= ry {
        for (i, j) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let (u, v) = (cx + i * x, cy + j * y);
            if u > 0 && u < 318 && (24..215).contains(&v) {
                fill(d, u, v, 2, 2, colour);
            }
        }
        if y == ry && x == 0 {
            break;
        }
        if x > 0 && b * x * x + a * y * y >= a * b {
            x -= 1;
        } else {
            y += 1;
        }
    }
}

/// The live picture. `side` 0: the partner, 1: the selfie.
pub fn viewfinder(
    d: &mut Screen,
    picture: &Picture,
    track: &Track,
    side: usize,
    fr: French,
    poll: Poll,
) {
    for (n, (line, from)) in d
        .chunks_exact_mut(WIDTH)
        .zip(picture.chunks_exact(WIDTH))
        .enumerate()
    {
        if (24..216).contains(&n) {
            for (to, &from) in line.iter_mut().zip(from) {
                *to = from as u16;
            }
        } else {
            line.fill(INK);
        }
        if n % 32 == 0 {
            poll();
        }
    }
    let ready = track.ready();
    let title = if side == 0 {
        fr.or("A   VOTRE PARTENAIRE", "A   YOUR PARTNER")
    } else {
        fr.or("B   VOTRE SELFIE", "B   YOUR SELFIE")
    };
    label(d, 9, 5, title, WHITE);
    label(d, 274, 5, if side == 0 { "1-2" } else { "2-2" }, MINT);
    if ready {
        center(d, 222, fr.or("PR@T A CAPTURER", "READY TO CAPTURE"), MINT);
    } else {
        center(
            d,
            222,
            fr.or("RECHERCHE DU VISAGE", "LOOKING FOR FACE"),
            CYAN,
        );
    }
    oval(d, track, if ready { MINT } else { WHITE });
}

/// The two faces and how they are mixed.
#[derive(Clone, Copy)]
pub struct Mix<'a> {
    pub faces: &'a [Portrait; 2],
    pub mode: Mode,
}

/// One variation, small.
fn tile(d: &mut Screen, mix: Mix, n: u32, x: usize, y: usize, size: usize, poll: Poll) {
    for (row, line) in d.chunks_exact_mut(WIDTH).skip(y).take(size).enumerate() {
        for (column, to) in line[x..x + size].iter_mut().enumerate() {
            let dot = |n: usize| ((2 * n + 1) * SIZE / (2 * size)) as i32;
            *to = sample(mix.faces, mix.mode, n, dot(column), dot(row)) as u16;
        }
        if row % 16 == 0 {
            poll();
        }
    }
}

/// The three variations, or number `detail` (1 to 3) alone, larger.
pub fn review(d: &mut Screen, mix: Mix, detail: u32, fr: French, poll: Poll) {
    clear(d);
    let name = match mix.mode {
        Mode::Slices => fr.or("BANDES", "SLICES"),
        Mode::Mosaic => fr.or("MOSAIQUE", "MOSAIC"),
        Mode::Halves => fr.or("MOITI@S", "HALVES"),
    };
    if detail != 0 {
        label(d, 9, 5, name, CYAN);
        label(d, 272, 5, &line!("{detail}-3"), MINT);
        tile(d, mix, detail - 1, 76, 24, 168, poll);
    } else {
        label(d, 6, 9, fr.or("CADAVRE EXQUIS", "EXQUISITE CORPSE"), MINT);
        label(d, 314 - 12 * name.len() as i32, 9, name, WHITE);
        center(d, 34, fr.or("ALIGNEMENT AUTO", "AUTO ALIGNED"), CYAN);
        for n in 0..3 {
            let x = 6 + n * 104;
            fill(d, x - 2, 57, 104, 104, WHITE);
            tile(d, mix, n as u32, x as usize, 59, 100, poll);
        }
    }
    action(d, Icon::Up, "ZOOM");
    action(d, Icon::Back, fr.or("REFAIRE B", "RETAKE B"));
    action(d, Icon::Shutter, "MODE");
    action(d, Icon::Print, fr.or("IMPRIMER", "PRINT"));
}

pub fn printing(d: &mut Screen, number: u32, fr: French) {
    notice(
        d,
        &line!(
            "{} {number} {} 3",
            fr.or("IMPRESSION", "PRINTING"),
            fr.or("SUR", "OF")
        ),
    );
}

/// Between two prints: the next one, `number`, and the seconds until it starts.
pub fn countdown(d: &mut Screen, mix: Mix, number: u32, seconds: u32, fr: French, poll: Poll) {
    clear(d);
    center(
        d,
        15,
        &line!("PHOTO {number} {} 3", fr.or("SUR", "OF")),
        MINT,
    );
    tile(d, mix, number - 1, 96, 39, 128, poll);
    center(
        d,
        179,
        &line!("{} {seconds} S", fr.or("SUITE DANS", "NEXT IN")),
        WHITE,
    );
    center(d, 211, fr.or("RETOUR   ANNULER", "BACK   CANCEL"), CYAN);
}

/// A sensor that gives no picture.
pub fn sensor_problem(d: &mut Screen, build: &str, side: usize, what: [&str; 2], fr: French) {
    clear(d);
    label(d, 5, 8, &line!("BUILD {build:.16}"), WHITE);
    label(d, 5, 50, &line!("SENSOR {side}: NO PICTURE"), WHITE);
    label(d, 5, 92, what[0], WHITE);
    label(d, 5, 113, what[1], WHITE);
    action(d, Icon::Shutter, fr.or("R@ESSAYER", "RETRY"));
    icon(d, 180, 219, Icon::Power);
    label(d, 206, 221, "1 S", WHITE);
}

/// A print that stopped or did not start. `ready`: PRINT does what is offered from now on.
pub fn alert(d: &mut Screen, job: &Job, retry: Retry, ready: bool, fr: French) {
    let restart = fr.or("RED@MARREZ LA CAM@RA", "RESTART THE CAMERA");
    let stop = fr.or("SUSPENDEZ LES TIRAGES", "STOP PRINTING");
    let unavailable = (
        fr.or("IMPRIMANTE INDISPONIBLE", "PRINTER NOT READY"),
        restart,
    );
    let (why, tip) = match (job.issue, job.outcome) {
        (Issue::Dark, _) => (
            fr.or("IMAGE TROP SOMBRE", "IMAGE TOO DARK"),
            fr.or("@CLAIREZ DAVANTAGE", "ADD MORE LIGHT"),
        ),
        (Issue::Busy, _) => (
            fr.or("IMPRIMANTE OCCUP@E", "PRINTER BUSY"),
            fr.or("PATIENTEZ UN INSTANT", "WAIT A MOMENT"),
        ),
        (Issue::Count, _) => (fr.or("TIRAGE INCOMPLET", "PRINT COUNT ERROR"), restart),
        (Issue::Feed, _) => (fr.or("AVANCE INSUFFISANTE", "FEED COUNT ERROR"), restart),
        (Issue::Driver, Outcome::RefusedNoPaper | Outcome::PaperOut) => (
            fr.or("PAS DE PAPIER", "OUT OF PAPER"),
            if retry == Retry::NewRoll {
                fr.or("CHANGEZ LE ROULEAU", "REPLACE THE ROLL")
            } else {
                fr.or("V@RIFIEZ LE ROULEAU", "CHECK THE ROLL")
            },
        ),
        (Issue::Driver, Outcome::RefusedHot | Outcome::StoppedHot) => (
            fr.or("TROP CHAUD", "PRINTER TOO HOT"),
            fr.or("LAISSEZ REFROIDIR", "LET IT COOL DOWN"),
        ),
        (Issue::Driver, Outcome::RefusedThermistor | Outcome::StoppedThermistor) => {
            (fr.or("ERREUR DE SONDE", "TEMPERATURE SENSOR"), stop)
        }
        (Issue::Driver, Outcome::StoppedStrobe) => {
            (fr.or("CHAUFFE INTERROMPUE", "HEATING STOPPED"), stop)
        }
        _ => unavailable,
    };
    clear(d);
    let phase = if job.lines == LINES && job.fed < job.feed_asked {
        fr.or("AVANCE INTERROMPUE", "FEED STOPPED")
    } else if job.pulses != 0 || job.lines != 0 {
        fr.or("TIRAGE INTERROMPU", "PRINT STOPPED")
    } else {
        fr.or("TIRAGE REFUS@", "PRINT REFUSED")
    };
    let of = fr.or("SUR", "OF");
    center(d, 9, &line!("{phase} {} {of} 3", job.number), CYAN);
    center(d, 37, why, MINT);
    center(d, 60, tip, WHITE);
    fill(d, 12, 84, 296, 2, CYAN);
    label(
        d,
        12,
        96,
        &line!(
            "{} {} {of} {}",
            fr.or("LIGNES", "ROWS"),
            job.lines,
            job.lines_asked
        ),
        WHITE,
    );
    label(
        d,
        12,
        119,
        &line!(
            "{} {} {of} {}",
            fr.or("AVANCE", "FEED"),
            job.fed,
            job.feed_asked
        ),
        WHITE,
    );
    let code = if job.issue == Issue::Driver {
        job.outcome as u32
    } else {
        20 + job.issue as u32
    };
    label(d, 12, 142, &line!("ADC {}    E{code}", job.adc), CYAN);
    let offer = match retry {
        Retry::CloseOnly => None,
        Retry::FinishRows => Some(fr.or("FINIR LE TIRAGE", "FINISH PRINT")),
        Retry::FinishFeed => Some(fr.or("FINIR L'AVANCE", "FINISH FEED")),
        Retry::NewRoll => Some(fr.or("R@IMPRIMER LA PHOTO", "REPRINT PHOTO")),
        Retry::TryFirst => Some(fr.or("R@ESSAYER", "TRY AGAIN")),
    };
    if let Some(offer) = offer {
        if ready {
            action(d, Icon::Print, offer);
        } else {
            center(d, 174, fr.or("PATIENTEZ...", "PLEASE WAIT..."), CYAN);
        }
    }
    action(d, Icon::Back, fr.or("FERMER L'ALERTE", "DISMISS ALERT"));
}

const _: () = assert!(HEIGHT == crate::tracker::HEIGHT && WIDTH == crate::tracker::WIDTH);
