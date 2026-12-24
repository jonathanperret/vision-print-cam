//! The memory card: the settings file and the photos, `/PHOTO/PHOnnnnn.JPG` (the stock firmware's names). A photo is encoded at
//! once and written a piece at a time ([`Store::step`]), so that the live picture can run meanwhile; the card is then with the file.
use crate::settings::{self, Settings};
use alloc::{format, string::String};
use core::ops::Range;
use apx::{
    camera::{PHOTO_HEIGHT, PHOTO_WIDTH, Photo},
    card::{Card, CardError, Mode, OwnedFile},
    clock,
    jpeg::{DateTime, Jpeg},
    println,
    time::Instant,
};

pub struct Store {
    jpeg: Jpeg,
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
    /// What is left to write, in the codec's buffer.
    left: Range<usize>,
    from: Instant,
}

/// Bytes written in one step, about 10 ms.
const STEP_BYTES: usize = 4096;
/// libjpeg's scale.
const QUALITY: u8 = 90;

impl Store {
    pub fn new() -> Store {
        Store { jpeg: Jpeg::take().unwrap(), card: None, next: None, job: None, later: None }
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

    /// Encodes a photo and makes its file, under the next free number; [`Store::step`] then writes it. Returns the name.
    /// Not while [`Store::saving`].
    pub fn start_photo(&mut self, photo: &Photo<'_>) -> Result<String, CardError> {
        let date = clock::now().map(|c| DateTime { year: c.year as u16, month: c.month as u8, day: c.day as u8, hour: c.hour as u8, minute: c.minute as u8, second: c.second as u8 });
        let from = Instant::now();
        let left = self.jpeg.encode_photo_to(photo.luma(), photo.chroma(), PHOTO_WIDTH, PHOTO_HEIGHT, QUALITY, date.as_ref()).map_err(|e| {
            println!("camera: jpeg: {}", e.text());
            CardError::Other(0)
        })?;
        println!("camera: encoded {} bytes in {} ms", left.len(), from.ms_since());
        let known = self.next.take();
        let from = Instant::now();
        let (name, number) = self.with(|card| {
            let mut number = match known {
                Some(n) => n,
                None => next_number(card)?,
            };
            loop {
                let name = format!("PHO{number:05}.JPG");
                match card.open_with(&format!("/PHOTO/{name}"), Mode::CreateNew) {
                    Ok(file) => break file.close().map(|()| (name, number)),
                    // another card than the one looked through, or files added meanwhile
                    Err(CardError::Exists | CardError::NotFound) => number = next_number(card)?,
                    Err(e) => return Err(e),
                }
            }
        })?;
        let card = self.card.take().ok_or(CardError::NoCard)?;
        let file = match card.into_file(&format!("/PHOTO/{name}"), Mode::Edit) {
            Ok(file) => file,
            Err((card, e)) => {
                self.card = Some(card);
                return Err(e);
            }
        };
        println!("camera: {name} created in {} ms", from.ms_since());
        self.job = Some(Job { file, name: name.clone(), number, left, from: Instant::now() });
        Ok(name)
    }

    /// Writes the next piece of the photo. `Some` when the file is done with, one way or the other.
    pub fn step(&mut self) -> Option<Result<String, CardError>> {
        let job = self.job.as_mut()?;
        let piece = job.left.start..job.left.end.min(job.left.start + STEP_BYTES);
        job.left.start = piece.end;
        let wrote = job.file.write(self.jpeg.encoded(piece));
        if wrote.is_ok() && !job.left.is_empty() {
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
