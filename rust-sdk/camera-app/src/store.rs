//! The memory card: the settings file and the photos, `/PHOTO/PHOnnnnn.BMP` (the stock firmware's names).
use crate::settings::{self, Settings};
use alloc::{format, string::String, vec::Vec};
use apx::{
    camera::{PHOTO_HEIGHT, PHOTO_WIDTH, Photo},
    card::{Card, CardError, Mode},
    println,
};

pub struct Store {
    card: Option<Card>,
}

impl Store {
    pub const fn new() -> Store {
        Store { card: None }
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
                found
            }
            Err(e) => {
                println!("camera: card: {e:?}");
                None
            }
        }
    }

    /// Runs `what` on the card. A card that was changed answers with errors: it is then mounted again, once.
    fn with<T>(&mut self, mut what: impl FnMut(&Card) -> Result<T, CardError>) -> Result<T, CardError> {
        let had = self.card.is_some();
        for again in [had, false] {
            if self.card.is_none() {
                self.card = Some(Card::mount()?);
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

    /// The photo under the next free number; returns the name.
    pub fn save_photo(&mut self, photo: &Photo<'_>) -> Result<String, CardError> {
        self.with(|card| {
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
            let name = format!("PHO{:05}.BMP", last + 1);
            let path = format!("/PHOTO/{name}");
            let mut file = card.open_with(&path, Mode::CreateNew)?;
            match write_bmp(&mut file, photo) {
                Ok(()) => file.close()?,
                Err(e) => {
                    drop(file);
                    let _ = card.remove(&path); // no half photo left behind
                    return Err(e);
                }
            }
            Ok(name)
        })
    }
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
