//! The memory card: the settings file and the photos, `/PHOTO/PHOnnnnn.BMP` (the stock firmware's names). A photo is written a
//! piece at a time ([`Store::step`]), so that the live picture can run meanwhile; the card is then with the file.
use crate::settings::{self, Settings};
use alloc::{format, string::String, vec::Vec};
use apx::{
    camera::{PHOTO_HEIGHT, PHOTO_WIDTH, Photo},
    card::{Card, CardError, Mode, OwnedFile},
    println,
    time::Instant,
};

pub struct Store {
    card: Option<Card>,
    /// The number of the next photo, once `/PHOTO` has been looked through.
    next: Option<u32>,
    job: Option<Job>,
    /// Settings changed while a photo was being written: saved after it.
    later: Option<Settings>,
}

/// A photo on its way to the card.
struct Job {
    file: OwnedFile,
    name: String,
    number: u32,
    /// Rows written, bottom row first.
    rows: usize,
    from: Instant,
}

/// Rows written in one step: 3.8 KB, about 10 ms.
const STEP_ROWS: usize = 2;

impl Store {
    pub const fn new() -> Store {
        Store { card: None, next: None, job: None, later: None }
    }
    pub fn present(&self) -> bool {
        self.card.is_some() || self.job.is_some()
    }
    pub fn saving(&self) -> bool {
        self.job.is_some()
    }
    /// Mounts the card if it is not; reads the settings from it when it has just arrived.
    pub fn look(&mut self) -> Option<Settings> {
        if self.card.is_some() || self.job.is_some() {
            return None;
        }
        match Card::mount() {
            Ok(card) => {
                let found = card.read(settings::PATH).ok().map(|d| Settings::parse(&String::from_utf8_lossy(&d)));
                println!("camera: card mounted, settings {}", if found.is_some() { "read" } else { "not there" });
                self.card = Some(card);
                self.next = None;
                found
            }
            Err(e) => {
                println!("camera: card: {e:?}");
                None
            }
        }
    }

    /// Hands the card over (to the USB disk); [`Store::give`] brings one back.
    pub fn take(&mut self) -> Result<Card, CardError> {
        self.next = None;
        match self.card.take() {
            Some(card) => Ok(card),
            None => Card::mount(),
        }
    }
    pub fn give(&mut self, card: Card) {
        self.card = Some(card);
    }

    /// The settings as the card has them now.
    pub fn reread(&mut self) -> Option<Settings> {
        let data = self.card.as_ref()?.read(settings::PATH).ok()?;
        Some(Settings::parse(&String::from_utf8_lossy(&data)))
    }

    /// Runs `what` on the card. A card that was changed answers with errors: it is then mounted again, once.
    fn with<T>(&mut self, mut what: impl FnMut(&Card) -> Result<T, CardError>) -> Result<T, CardError> {
        let had = self.card.is_some();
        for again in [had, false] {
            if self.card.is_none() {
                self.card = Some(Card::mount()?);
                self.next = None;
            }
            match what(self.card.as_ref().unwrap()) {
                Err(e @ (CardError::Io | CardError::NoCard | CardError::Other(_))) => {
                    self.card = None;
                    if !again {
                        return Err(e);
                    }
                }
                r => return r,
            }
        }
        Err(CardError::Io)
    }

    pub fn save_settings(&mut self, s: Settings) {
        if self.job.is_some() {
            self.later = Some(s);
            return;
        }
        let text = s.to_text();
        let r = self.with(|card| {
            let mut f = card.open_with(settings::PATH, Mode::Replace)?;
            f.write(text.as_bytes())?;
            f.close()
        });
        match r {
            Ok(()) => println!("camera: settings saved"),
            Err(e) => println!("camera: settings not saved: {e:?}"),
        }
    }

    /// Makes `/PHOTO` and finds the next free number ahead of the first photo, so that it does not wait for that.
    pub fn prepare(&mut self) {
        if self.card.is_none() || self.next.is_some() {
            return;
        }
        let from = Instant::now();
        match self.with(next_number) {
            Ok(n) => {
                println!("camera: /PHOTO: next {n}, found in {} ms", from.ms_since());
                self.next = Some(n);
            }
            Err(e) => println!("camera: /PHOTO: {e:?}"),
        }
    }

    /// Makes the file of a photo, under the next free number; [`Store::step`] then writes it. Returns the name.
    /// Not while [`Store::saving`].
    pub fn start_photo(&mut self) -> Result<String, CardError> {
        let known = self.next.take();
        let from = Instant::now();
        let (name, number) = self.with(|card| {
            let mut number = match known {
                Some(n) => n,
                None => next_number(card)?,
            };
            loop {
                let name = format!("PHO{number:05}.BMP");
                match card.open_with(&format!("/PHOTO/{name}"), Mode::CreateNew) {
                    Ok(file) => break file.close().map(|()| (name, number)),
                    // another card than the one looked through, or files added meanwhile
                    Err(CardError::Exists | CardError::NotFound) => number = next_number(card)?,
                    Err(e) => return Err(e),
                }
            }
        })?;
        let card = self.card.take().ok_or(CardError::NoCard)?;
        let mut file = match card.into_file(&format!("/PHOTO/{name}"), Mode::Edit) {
            Ok(file) => file,
            Err((card, e)) => {
                self.card = Some(card);
                return Err(e);
            }
        };
        if let Err(e) = file.write(&bmp_header()) {
            self.fail(file, &name);
            return Err(e);
        }
        println!("camera: {name} created in {} ms", from.ms_since());
        self.job = Some(Job { file, name: name.clone(), number, rows: 0, from: Instant::now() });
        Ok(name)
    }

    /// Writes the next piece of the photo. `Some` when the file is done with, one way or the other.
    pub fn step(&mut self, photo: &Photo<'_>) -> Option<Result<String, CardError>> {
        let job = self.job.as_mut()?;
        let mut block = Vec::new();
        block.resize(STEP_ROWS * 3 * PHOTO_WIDTH, 0);
        let mut row = [[0u8; 3]; PHOTO_WIDTH];
        for (i, out) in block.chunks_exact_mut(3 * PHOTO_WIDTH).enumerate() {
            photo.row_rgb(PHOTO_HEIGHT - 1 - job.rows - i, &mut row);
            for (o, &[r, g, b]) in out.as_chunks_mut::<3>().0.iter_mut().zip(row.iter()) {
                *o = [b, g, r];
            }
        }
        let wrote = job.file.write(&block);
        job.rows += STEP_ROWS;
        if wrote.is_ok() && job.rows < PHOTO_HEIGHT {
            return None;
        }
        let job = self.job.take()?;
        let result = match wrote {
            Ok(()) => {
                let (card, closed) = job.file.finish();
                self.card = Some(card);
                if closed.is_ok() {
                    println!("camera: {} written in {} ms", job.name, job.from.ms_since());
                    self.next = Some(job.number + 1);
                } else {
                    self.card = None; // to be mounted again
                }
                closed.map(|()| job.name)
            }
            Err(e) => {
                self.fail(job.file, &job.name);
                Err(e)
            }
        };
        if let Some(s) = self.later.take() {
            self.save_settings(s);
        }
        Some(result)
    }

    /// No half photo left behind.
    fn fail(&mut self, file: OwnedFile, name: &str) {
        let (card, _) = file.finish();
        let _ = card.remove(&format!("/PHOTO/{name}"));
        self.card = Some(card);
    }
}

fn next_number(card: &Card) -> Result<u32, CardError> {
    match card.create_dir("/PHOTO") {
        Ok(()) | Err(CardError::Exists) => {}
        Err(e) => return Err(e),
    }
    let mut last = 0;
    for entry in card.read_dir("/PHOTO")? {
        let name = entry?.name.to_ascii_uppercase();
        let number = name.strip_prefix("PHO").and_then(|s| s.split_once('.')).and_then(|(n, _)| n.parse::<u32>().ok());
        last = last.max(number.unwrap_or(0));
    }
    Ok(last + 1)
}

fn bmp_header() -> [u8; 54] {
    const W: usize = PHOTO_WIDTH;
    const H: usize = PHOTO_HEIGHT;
    let mut header = [0u8; 54];
    header[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, 54 + 3 * W * H), (10, 54), (14, 40), (18, W), (22, H), (26, 1 | 24 << 16), (34, 3 * W * H)] {
        header[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    header
}
