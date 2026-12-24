//! The memory card: the settings file and the photos, `/PHOTO/PHOnnnnn.BMP` (the stock firmware's names).
use crate::settings::{self, Settings};
use alloc::{format, string::String, vec::Vec};
use apx::{
    camera::{PHOTO_HEIGHT, PHOTO_WIDTH, Photo},
    card::{Card, CardError, Mode},
    println,
    time::Instant,
};

pub struct Store {
    card: Option<Card>,
    /// The number of the next photo, once `/PHOTO` has been looked through.
    next: Option<u32>,
}

impl Store {
    pub const fn new() -> Store {
        Store { card: None, next: None }
    }
    pub fn present(&self) -> bool {
        self.card.is_some()
    }
    /// Mounts the card if it is not; reads the settings from it when it has just arrived.
    pub fn look(&mut self) -> Option<Settings> {
        if self.card.is_some() {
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

    /// The photo under the next free number; returns the name.
    pub fn save_photo(&mut self, photo: &Photo<'_>) -> Result<String, CardError> {
        let known = self.next.take();
        let (name, number) = self.with(|card| {
            let mut number = match known {
                Some(n) => n,
                None => next_number(card)?,
            };
            let from = Instant::now();
            let (name, mut file) = loop {
                let name = format!("PHO{number:05}.BMP");
                match card.open_with(&format!("/PHOTO/{name}"), Mode::CreateNew) {
                    Ok(file) => break (name, file),
                    // another card than the one looked through, or files added meanwhile
                    Err(CardError::Exists | CardError::NotFound) => number = next_number(card)?,
                    Err(e) => return Err(e),
                }
            };
            println!("camera: {name} created in {} ms", from.ms_since());
            let from = Instant::now();
            match write_bmp(&mut file, photo) {
                Ok(()) => file.close()?,
                Err(e) => {
                    drop(file);
                    let _ = card.remove(&format!("/PHOTO/{name}")); // no half photo left behind
                    return Err(e);
                }
            }
            println!("camera: {name} written in {} ms", from.ms_since());
            Ok((name, number))
        })?;
        self.next = Some(number + 1);
        Ok(name)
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

fn write_bmp(file: &mut apx::card::File<'_>, photo: &Photo<'_>) -> Result<(), CardError> {
    const W: usize = PHOTO_WIDTH;
    const H: usize = PHOTO_HEIGHT;
    const ROWS: usize = 4;
    let mut header = [0u8; 54];
    header[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, 54 + 3 * W * H), (10, 54), (14, 40), (18, W), (22, H), (26, 1 | 24 << 16), (34, 3 * W * H)] {
        header[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    file.write(&header)?;
    let mut block = Vec::new();
    block.resize(ROWS * 3 * W, 0);
    let mut row = [[0u8; 3]; W];
    for top in (0..H).step_by(ROWS) {
        // bottom row first
        for (i, out) in block.chunks_exact_mut(3 * W).enumerate() {
            photo.row_rgb(H - 1 - top - i, &mut row);
            for (o, &[r, g, b]) in out.as_chunks_mut::<3>().0.iter_mut().zip(row.iter()) {
                *o = [b, g, r];
            }
        }
        file.write(&block)?;
        apx::service();
    }
    Ok(())
}
