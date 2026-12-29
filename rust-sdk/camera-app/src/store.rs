//! The memory card: the settings file and the photos, `/PHOTO/PHOnnnnn.JPG` (the stock firmware's names). A photo is encoded at
//! once into a queue in RAM, so that the next one can be taken; the queue is written a piece at a time ([`Store::step`]), so that
//! the live picture can run meanwhile. The card is with the file while one is being written.
use crate::saved;
use crate::settings::{self, Settings};
use jt5295::saved::Record;
use alloc::{boxed::Box, collections::VecDeque, format, string::String, vec::Vec};
use core::{mem::take, ops::Range};
use apx::{
    camera::{PHOTO_HEIGHT, PHOTO_WIDTH, Photo},
    card::{Card, CardError, Mode, OwnedFile},
    clock,
    jpeg::{DateTime, Jpeg, Picture, Rect},
    ladder::Calibration,
    printer::Page,
    println,
    time::Instant,
};

pub struct Store {
    jpeg: Jpeg,
    card: Option<Card>,
    /// The number of the next photo, once `/PHOTO` has been looked through.
    next: Option<u32>,
    /// The queue's memory, and in it the photos still to be written, the oldest first.
    memory: Vec<Block>,
    queue: VecDeque<Range<usize>>,
    /// The first of them, once it is being written.
    job: Option<Job>,
    /// Settings changed while a photo was being written: saved after it.
    later: Option<Settings>,
    /// The settings go to the flash, not to the card ([`saved`]).
    flash: bool,
}

/// A photo on its way to the card.
struct Job {
    /// The file once it is open; before that, its number once it is made.
    file: Option<OwnedFile>,
    number: Option<u32>,
    name: String,
    /// What is left to write, in the queue's memory.
    left: Range<usize>,
    from: Instant,
}

/// Why a photo was not taken into the queue.
pub enum Refused {
    Full,
    Failed(CardError),
}

/// Room for photos not yet written, on the heap: eight of 64 KB, about twelve as they mostly are. The rest of the heap is for
/// the camera's second 640 x 480 picture, the video recorder's buffers, the microphone, play back's picture (761 KB) and the
/// debug link's copy of the screen (115 KB): all of them must fit, some in one piece, with some tens of KB to spare for the program to grow.
const QUEUE_BYTES: usize = 512 * 1024;
/// The card's transfers like their alignment.
#[repr(C, align(32))]
#[derive(Clone, Copy)]
struct Block([u8; 32]);

fn part(memory: &mut [Block], piece: Range<usize>) -> &mut [u8] {
    // SAFETY: a Block is 32 bytes and nothing else.
    let bytes = unsafe { core::slice::from_raw_parts_mut(memory.as_mut_ptr().cast::<u8>(), size_of_val(memory)) };
    &mut bytes[piece]
}

/// Where `length` bytes go in a ring of which `queue` is in use: each piece in one part, from a multiple of 32.
fn room(queue: &VecDeque<Range<usize>>, size: usize, length: usize) -> Option<usize> {
    let (Some(first), Some(last)) = (queue.front(), queue.back()) else { return (length <= size).then_some(0) };
    let head = last.end.next_multiple_of(32);
    if last.start < first.start {
        (head + length <= first.start).then_some(head)
    } else if head + length <= size {
        Some(head)
    } else {
        (length <= first.start).then_some(0)
    }
}

/// Bytes written in one step, about 10 ms.
const STEP_BYTES: usize = 4096;
const LOG: &str = "/CAMERA.LOG";
const OLD_LOG: &str = "/CAMERA.OLD";
const LOG_BYTES: u64 = 64 * 1024;
/// libjpeg's scale.
const QUALITY: u8 = 90;

/// Without it the camera still works: every photo is then refused, with a message.
fn queue_memory() -> Vec<Block> {
    let mut memory = Vec::new();
    if memory.try_reserve_exact(QUEUE_BYTES / 32).is_ok() {
        memory.resize(QUEUE_BYTES / 32, Block([0; 32]));
    } else {
        println!("camera: no memory for the photos' queue");
    }
    memory
}

impl Store {
    pub fn new() -> Store {
        Store { jpeg: Jpeg::take().unwrap(), card: None, next: None, memory: queue_memory(), queue: VecDeque::new(), job: None, later: None,
            flash: saved::ours() }
    }
    pub fn present(&self) -> bool {
        self.card.is_some() || self.job.is_some()
    }
    /// Whether photos are still to be written.
    pub fn saving(&self) -> bool {
        !self.queue.is_empty()
    }
    pub fn pending(&self) -> usize {
        self.queue.len()
    }
    fn kept(&self) -> Option<Record> {
        Record::read().filter(|r| !r.settings().is_empty())
    }
    /// The settings that the flash has.
    pub fn settings(&self) -> Option<Settings> {
        self.kept().map(|r| Settings::parse(r.settings()))
    }
    /// The first time in a camera: the settings and the calibration that its card has go to the flash. Without a card, another time.
    pub fn move_in(&mut self, s: Settings) {
        if !self.flash || self.card.is_none() || self.kept().is_some() {
            return;
        }
        let keys = self.keys_on_card().map(|k| format!("{k}"));
        saved::write(Some(&s.to_text()), keys.as_deref());
    }
    fn keys_on_card(&self) -> Option<Calibration> {
        let data = self.card.as_ref()?.read(apx::ladder::PATH).ok()?;
        Calibration::parse(core::str::from_utf8(&data).ok()?)
    }
    /// Mounts the card if it is not; reads the settings from it when it has just arrived, unless the flash has some.
    pub fn look(&mut self) -> Option<Settings> {
        if self.card.is_some() || self.job.is_some() {
            return None;
        }
        match Card::mount() {
            Ok(card) => {
                let found = if self.kept().is_some() { None } else { card.read(settings::PATH).ok().map(|d| Settings::parse(&String::from_utf8_lossy(&d))) };
                println!("camera: card mounted, settings {}", if self.kept().is_some() { "in the flash" } else if found.is_some() { "read" } else { "not there" });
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

    /// Erases the card but for the keys' calibration. Not while [`Store::saving`].
    pub fn format(&mut self) -> Result<(), CardError> {
        let keys = if self.flash { None } else { self.keys_on_card() };
        self.card = None; // unmounted
        self.next = None;
        self.card = Some(Card::format()?);
        if let Some(keys) = keys {
            println!("camera: keys written back: {:?}", self.save_keys(&keys));
        }
        Ok(())
    }

    /// What the keys of this camera read, for the games.
    pub fn save_keys(&mut self, keys: &Calibration) -> Result<(), CardError> {
        let text = format!("{keys}");
        if self.flash && saved::write(None, Some(&text)) {
            return Ok(());
        }
        self.with(|card| {
            let mut f = card.open_with(apx::ladder::PATH, Mode::Replace)?;
            f.write(text.as_bytes())?;
            f.close()
        })
    }

    /// The settings as the card has them now, if they are kept there.
    pub fn reread(&mut self) -> Option<Settings> {
        if self.kept().is_some() {
            return None;
        }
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

    /// Adds what the console has printed since the last time to `/CAMERA.LOG`; at 64 KB that becomes `/CAMERA.OLD`. Nothing
    /// without the card, or while a photo is being written.
    pub fn save_log(&mut self) {
        if self.card.is_none() || self.job.is_some() || apx::console::unsaved().is_empty() {
            return;
        }
        // not news for the computer that has the card as its disk: it would be told every few seconds, for ever
        let r = apx::card::unnoticed(|| self.with(|card| {
            if card.metadata(LOG).is_ok_and(|e| e.size >= LOG_BYTES) {
                let _ = card.remove(OLD_LOG);
                card.rename(LOG, OLD_LOG)?;
            }
            let mut f = card.open_with(LOG, Mode::Append)?;
            // two pieces at most: the ring's end and its start
            for _ in 0..2 {
                let piece = apx::console::unsaved();
                f.write(piece)?;
                apx::console::saved(piece.len());
            }
            f.close()
        }));
        if let Err(e) = r {
            println!("camera: log not saved: {e:?}");
        }
    }

    pub fn save_settings(&mut self, s: Settings) {
        if self.flash && saved::write(Some(&s.to_text()), None) {
            return;
        }
        if self.job.is_some() {
            self.later = Some(s);
            return;
        }
        let text = s.to_text();
        // no news for the computer that has the card as its disk
        let r = apx::card::unnoticed(|| self.with(|card| {
            let mut f = card.open_with(settings::PATH, Mode::Replace)?;
            f.write(text.as_bytes())?;
            f.close()
        }));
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

    /// The queue's memory, for the webcam's own use while nothing is queued.
    pub fn lend(&mut self) -> &mut [u8] {
        assert!(self.queue.is_empty());
        let size = size_of_val(&self.memory[..]);
        part(&mut self.memory, 0..size)
    }

    /// Does `work` with the queue's memory back in the heap, for what needs much of it for a moment. Nothing may be queued.
    pub fn without_queue<T>(&mut self, work: impl FnOnce() -> T) -> T {
        assert!(self.queue.is_empty());
        self.memory = Vec::new();
        let result = work();
        self.memory = queue_memory();
        result
    }

    /// The queue's memory for a film's writes, if nothing is queued; until [`Store::memory_back`] no photo can be queued.
    pub fn film_memory(&mut self) -> Option<&'static mut [u8]> {
        if self.saving() || self.memory.is_empty() {
            return None;
        }
        let memory = Box::leak(take(&mut self.memory).into_boxed_slice());
        // SAFETY: a Block is 32 bytes and nothing else.
        Some(unsafe { core::slice::from_raw_parts_mut(memory.as_mut_ptr().cast(), size_of_val(memory)) })
    }
    pub fn memory_back(&mut self, memory: &'static mut [u8]) {
        let blocks = core::ptr::slice_from_raw_parts_mut(memory.as_mut_ptr().cast::<Block>(), memory.len() / 32);
        // SAFETY: what `film_memory` gave.
        self.memory = Vec::from(unsafe { Box::from_raw(blocks) });
    }

    /// Encodes a photo into the queue; [`Store::step`] then writes it.
    pub fn start_photo(&mut self, photo: &Photo<'_>) -> Result<(), Refused> {
        let asked = Instant::now();
        let date = clock::now().map(|c| DateTime { year: c.year as u16, month: c.month as u8, day: c.day as u8, hour: c.hour as u8, minute: c.minute as u8, second: c.second as u8 });
        let dated = asked.ms_since();
        let from = Instant::now();
        let data = self.jpeg.encode_photo_to(photo.luma(), photo.chroma(), PHOTO_WIDTH, PHOTO_HEIGHT, QUALITY, date.as_ref()).map_err(|e| {
            println!("camera: jpeg: {}", e.text());
            Refused::Failed(CardError::Other(0))
        })?;
        let length = data.len();
        let start = room(&self.queue, size_of_val(&self.memory[..]), length).ok_or(Refused::Full)?;
        part(&mut self.memory, start..start + length).copy_from_slice(self.jpeg.encoded(data));
        self.queue.push_back(start..start + length);
        println!("camera: encoded {length} bytes in {} ms (the clock read in {dated} ms), {} to write", from.ms_since(), self.queue.len());
        Ok(())
    }

    /// Makes the file, under the next free number.
    fn create(&mut self) -> Result<(), CardError> {
        let known = self.next.take();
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
        let job = self.job.as_mut().unwrap();
        (job.name, job.number) = (name, Some(number));
        Ok(())
    }

    fn open_file(&mut self) -> Result<(), CardError> {
        let card = self.card.take().ok_or(CardError::NoCard)?;
        let job = self.job.as_mut().unwrap();
        match card.into_file(&format!("/PHOTO/{}", job.name), Mode::Edit) {
            Ok(file) => job.file = Some(file),
            Err((card, e)) => {
                self.card = Some(card);
                return Err(e);
            }
        }
        Ok(())
    }

    /// Does the next piece of the saving. `Some` when a file is written, or when it could not be: the queue is then given up,
    /// with the number of photos lost.
    pub fn step(&mut self) -> Option<Result<String, (CardError, usize)>> {
        let left = self.queue.front()?.clone();
        let job = self.job.get_or_insert_with(|| Job { file: None, number: None, name: String::new(), left, from: Instant::now() });
        let from = Instant::now();
        // one thing a turn, so that the live picture runs between them; a slow card is named in the log
        let (what, done) = if job.number.is_none() {
            ("create", self.create().map(|()| false))
        } else if let Some(file) = &mut job.file {
            let piece = job.left.start..job.left.end.min(job.left.start + STEP_BYTES);
            job.left.start = piece.end;
            let last = job.left.is_empty();
            ("write", file.write(part(&mut self.memory, piece)).map(|()| last))
        } else {
            ("open", self.open_file().map(|()| false))
        };
        if from.ms_since() > 30 {
            println!("camera: card: {what} took {} ms", from.ms_since());
        }
        let result = match done {
            Ok(false) => return None,
            Ok(true) => {
                let job = self.job.take()?;
                let closing = Instant::now();
                let (card, closed) = job.file?.finish();
                self.card = Some(card);
                match closed {
                    Ok(()) => {
                        println!("camera: {} written in {} ms, closed in {} ms", job.name, job.from.ms_since(), closing.ms_since());
                        self.next = job.number.map(|n| n + 1);
                        self.queue.pop_front();
                    }
                    Err(_) => self.card = None, // to be mounted again
                }
                closed.map(|()| job.name)
            }
            Err(e) => {
                let job = self.job.take()?;
                if let Some(file) = job.file {
                    self.fail(file, &job.name);
                } else if job.number.is_some() && let Some(card) = &self.card {
                    let _ = card.remove(&format!("/PHOTO/{}", job.name));
                }
                Err(e)
            }
        };
        let result = result.map_err(|e| {
            let lost = self.queue.len();
            self.queue.clear();
            println!("camera: {lost} photo(s) lost: {e:?}");
            (e, lost)
        });
        if let Some(s) = self.later.take() {
            self.save_settings(s);
        }
        Some(result)
    }

    /// The photos of `/PHOTO` and the films of `/VIDEO`, the oldest first: by the number in their names, which the two share.
    pub fn files(&mut self) -> Result<Vec<Item>, CardError> {
        self.with(|card| {
            let mut all = list(card, false)?;
            all.extend(list(card, true)?);
            crate::order::by_key(&mut all, |i| (number(&i.name), i.name.to_ascii_uppercase()));
            Ok(all)
        })
    }

    /// The names of the files in `/APPS`.
    pub fn programs(&mut self) -> Result<Vec<String>, CardError> {
        self.with(|card| {
            let entries = match card.read_dir("/APPS") {
                Ok(entries) => entries,
                Err(CardError::NotFound) => return Ok(Vec::new()),
                Err(e) => return Err(e),
            };
            entries.filter(|e| !e.as_ref().is_ok_and(|e| e.is_dir)).map(|e| e.map(|e| e.name)).collect()
        })
    }

    /// The beginning of a file of `/APPS`, as much as `to` holds.
    pub fn front(&mut self, name: &str, to: &mut [u8]) -> Option<usize> {
        self.with(|card| {
            let mut f = card.open(&format!("/APPS/{name}"))?;
            let mut read = 0;
            while read < to.len() {
                match f.read(&mut to[read..])? {
                    0 => break,
                    n => read += n,
                }
            }
            Ok(read)
        })
        .ok()
    }

    /// Lets go of the card, for someone else to use it. Not while [`Store::saving`].
    pub fn release(&mut self) {
        (self.card, self.next) = (None, None);
    }

    /// The card and the codec together, to play a film with.
    pub fn media(&mut self) -> Option<(&Card, &mut Jpeg)> {
        Some((self.card.as_ref()?, &mut self.jpeg))
    }
    pub fn jpeg(&mut self) -> &mut Jpeg {
        &mut self.jpeg
    }

    pub fn remove(&mut self, item: &Item) -> Result<(), CardError> {
        self.next = None;
        let path = item.path();
        self.with(|card| card.remove(&path))
    }

    /// A photo to the screen's picture. Not while [`Store::saving`].
    pub fn decode(&mut self, name: &str, picture: &mut Picture) -> Result<(), &'static str> {
        let card = self.card.as_ref().ok_or("no card")?;
        let mut file = card.open(&format!("/PHOTO/{name}")).map_err(|_| "not opened")?;
        self.jpeg.decode(&mut file, picture, Rect::SCREEN).map(|_| ()).map_err(|e| e.text())
    }

    /// A photo to the printer's page.
    pub fn decode_page(&mut self, name: &str, page: &mut Page) -> Result<(), &'static str> {
        let card = self.card.as_ref().ok_or("no card")?;
        let mut file = card.open(&format!("/PHOTO/{name}")).map_err(|_| "not opened")?;
        self.jpeg.decode_page(&mut file, page).map(|_| ()).map_err(|e| e.text())
    }

    /// When a photo was taken, by its Exif: the first text there of the form `2026:12:31 23:59:00`.
    pub fn taken(&self, name: &str) -> Option<clock::DateTime> {
        let mut head = [0; 512];
        let mut file = self.card.as_ref()?.open(&format!("/PHOTO/{name}")).ok()?;
        let n = file.read(&mut head).ok()?;
        head[..n].windows(19).find_map(|w| {
            let shape = w.iter().enumerate().all(|(i, &b)| match i {
                4 | 7 | 13 | 16 => b == b':',
                10 => b == b' ',
                _ => b.is_ascii_digit(),
            });
            let number = |at: usize, len: usize| w[at..at + len].iter().fold(0, |v, &b| 10 * v + (b - b'0') as u16);
            (shape && (1..=12).contains(&number(5, 2)) && (1..=31).contains(&number(8, 2))).then(|| clock::DateTime {
                year: number(0, 4), month: number(5, 2) as u8, day: number(8, 2) as u8,
                hour: number(11, 2) as u8, minute: number(14, 2) as u8, second: number(17, 2) as u8,
            })
        })
    }

    /// No half photo left behind.
    fn fail(&mut self, file: OwnedFile, name: &str) {
        let (card, _) = file.finish();
        let _ = card.remove(&format!("/PHOTO/{name}"));
        self.card = Some(card);
    }
}

/// A file of the play back page.
pub struct Item {
    pub name: String,
    pub film: bool,
}

impl Item {
    pub fn path(&self) -> String {
        format!("/{}/{}", if self.film { "VIDEO" } else { "PHOTO" }, self.name)
    }
}

fn list(card: &Card, film: bool) -> Result<Vec<Item>, CardError> {
    let mut all = Vec::new();
    let entries = match card.read_dir(if film { "/VIDEO" } else { "/PHOTO" }) {
        Ok(entries) => entries,
        Err(CardError::NotFound) => return Ok(all),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let upper = entry.name.to_ascii_uppercase();
        let ours = if film { upper.ends_with(".AVI") } else { upper.ends_with(".JPG") || upper.ends_with(".JPEG") };
        // not what another computer leaves beside its files
        if ours && !entry.is_dir && !entry.name.starts_with('.') {
            all.push(Item { name: entry.name, film });
        }
    }
    Ok(all)
}

/// The number in a name such as `PHO00012.JPG` or `MOV00013.AVI`; 0 for other names.
fn number(name: &str) -> u32 {
    let upper = name.to_ascii_uppercase();
    let rest = upper.strip_prefix("PHO").or_else(|| upper.strip_prefix("MOV"));
    rest.and_then(|s| s.split_once('.')).and_then(|(n, _)| n.parse().ok()).unwrap_or(0)
}

fn next_number(card: &Card) -> Result<u32, CardError> {
    match card.create_dir("/PHOTO") {
        Ok(()) | Err(CardError::Exists) => {}
        Err(e) => return Err(e),
    }
    let mut last = 0;
    for film in [false, true] {
        for item in list(card, film)? {
            last = last.max(number(&item.name));
        }
    }
    Ok(last + 1)
}

/// The name for a new film, and `/VIDEO` for it.
pub fn new_video(card: &Card) -> Result<String, CardError> {
    match card.create_dir("/VIDEO") {
        Ok(()) | Err(CardError::Exists) => {}
        Err(e) => return Err(e),
    }
    Ok(format!("MOV{:05}.AVI", next_number(card)?))
}

/// Deletes the oldest film but `keep`, to make room in loop recording. Whether one was deleted.
pub fn remove_oldest_video(card: &Card, keep: Option<&str>) -> bool {
    let Ok(films) = list(card, true) else { return false };
    let oldest = films.into_iter().filter(|i| number(&i.name) != 0 && Some(&*i.name) != keep).min_by_key(|i| number(&i.name));
    let Some(oldest) = oldest else { return false };
    println!("camera: card full: {} deleted", oldest.name);
    card.remove(&oldest.path()).is_ok()
}
