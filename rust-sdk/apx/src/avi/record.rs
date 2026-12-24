//! The recorder. The file: a header of 4096 bytes, then `movi` chunks that each end on a sector boundary (a picture is padded with
//! zeros after its end of image, the sound comes in chunks of 4088 bytes), so that the card is written in whole sectors, then `idx1`.
use super::AviError;
use crate::card::{Card, CardError, File, Mode};
use crate::jpeg::{HEAD_ROOM, Jpeg};
use crate::time::Instant;
use alloc::{boxed::Box, string::String};
use core::alloc::Layout;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Where the first chunk goes.
const DATA: u64 = 4096;
const ENTRIES: usize = 32768;
/// Bytes of sound in a chunk.
const SOUND: usize = 4088;
/// Set aside for the end of a file that fills the card.
const RESERVE: u64 = (ENTRIES * 16 + 8192) as u64;
const LARGEST: u64 = 1 << 30;
/// A frame in microseconds. The file runs at 20 a second, of which the sensor fills about 12 and the others are empty (they
/// show the picture before): the stock firmware's player does not open a file between 11 and 17 a second.
const SLOT: u64 = 50_000;
const AUDIO: u32 = 1 << 31;
/// A picture's size the quality is steered towards, to stay within what the card takes: over the first it goes down, under the
/// second back up.
const BIG: usize = 36 * 1024;
const SMALL: usize = 26 * 1024;
const LOWEST: u8 = 30;
const SYNC_MS: u32 = 10_000;

#[repr(C, align(32))]
struct Buffers {
    /// Each chunk's length, with `AUDIO` for sound.
    index: [u32; ENTRIES],
    /// A sound chunk being gathered; later the index and the header being written.
    chunk: [u8; 8 + SOUND],
}
static TAKEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub width: u16,
    pub height: u16,
    /// 16-bit mono sound at this rate, or none.
    pub audio_rate: Option<u32>,
    /// The length of one piece.
    pub max_ms: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Recording,
    PieceDone,
    CardFull,
}

/// What [`Recorder::finish`] wrote.
#[derive(Clone, Copy, Debug)]
pub struct Recorded {
    /// The file's frames, and of them those with a picture.
    pub frames: u32,
    pub pictures: u32,
    pub ms: u32,
    pub bytes: u64,
    /// The longest one write to the card took, and how many took more than 100 ms.
    pub longest_write_ms: u32,
    pub slow_writes: u32,
}

/// The card writes' times.
#[derive(Default)]
struct Waits {
    longest: u32,
    slow: u32,
}

impl Waits {
    fn time<T>(&mut self, write: impl FnOnce() -> T) -> T {
        let from = Instant::now();
        let result = write();
        let ms = from.ms_since();
        self.longest = self.longest.max(ms);
        self.slow += (ms > 100) as u32;
        result
    }
}

pub struct Recorder<'c> {
    card: &'c Card,
    file: Option<File<'c>>,
    reserve: String,
    path: String,
    settings: Settings,
    buffers: Box<Buffers>,
    entries: usize,
    /// The file's length up to the last whole chunk.
    end: u64,
    frames: u32,
    pictures: u32,
    /// Samples written, and samples in the chunk being gathered.
    samples: u64,
    gathered: usize,
    largest: u32,
    quality: u8,
    from: Instant,
    synced: u32,
    full: bool,
    waits: Waits,
}

fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

impl<'c> Recorder<'c> {
    /// Creates (or replaces) the file and sets room aside; [`CardError::Full`] if the card has not even that.
    pub fn create(card: &'c Card, path: &str, settings: &Settings) -> Result<Recorder<'c>, AviError> {
        if TAKEN.load(Relaxed) {
            return Err(AviError::InUse);
        }
        let dir = &path[..path.rfind('/').ok_or(CardError::BadPath)?];
        // SAFETY: the layout has a size, and zeros are a Buffers; the box takes the allocation over.
        let buffers = unsafe {
            let p = alloc::alloc::alloc_zeroed(Layout::new::<Buffers>());
            if p.is_null() {
                return Err(AviError::Memory);
            }
            Box::from_raw(p.cast::<Buffers>())
        };
        let reserve = alloc::format!("{dir}/RESERVE.TMP");
        let room = {
            let mut r = card.open_with(&reserve, Mode::Replace)?;
            r.seek(RESERVE)?;
            let ok = r.position() == RESERVE;
            r.close()?;
            ok
        };
        if !room {
            card.remove(&reserve)?;
            return Err(CardError::Full.into());
        }
        let file = match card.open_with(path, Mode::Replace) {
            Ok(file) => file,
            Err(e) => {
                let _ = card.remove(&reserve);
                return Err(e.into());
            }
        };
        TAKEN.store(true, Relaxed);
        let mut r = Recorder {
            card,
            file: Some(file),
            reserve,
            path: path.into(),
            settings: *settings,
            buffers,
            entries: 0,
            end: DATA,
            frames: 0,
            pictures: 0,
            samples: 0,
            gathered: 0,
            largest: 0,
            quality: u8::MAX,
            from: Instant::now(),
            synced: 0,
            full: false,
            waits: Waits::default(),
        };
        r.header(0, settings.audio_rate.unwrap_or(0), 0)?;
        r.file.as_mut().unwrap().sync()?;
        r.from = Instant::now();
        Ok(r)
    }

    /// Time since the start.
    pub fn ms(&self) -> u32 {
        self.from.ms_since()
    }
    /// Bytes written.
    pub fn bytes(&self) -> u64 {
        self.end
    }

    fn status(&mut self) -> Result<Status, AviError> {
        if self.full {
            return Ok(Status::CardFull);
        }
        let ms = self.ms();
        if ms.wrapping_sub(self.synced) >= SYNC_MS {
            let file = self.file.as_mut().unwrap();
            self.waits.time(|| file.sync())?;
            self.synced = ms;
        }
        let long = self.settings.max_ms.is_some_and(|max| ms >= max);
        Ok(if long || self.entries + 200 >= ENTRIES || self.end >= LARGEST { Status::PieceDone } else { Status::Recording })
    }

    /// Encodes a picture (NV21 planes of the settings' size, as the camera gives them) and writes it. `quality` is the best to
    /// use: it is lowered, a step at a time, while the pictures come out larger than 36 KB.
    pub fn video(&mut self, jpeg: &mut Jpeg, luma: &[u8], chroma: &[u8], quality: u8) -> Result<Status, AviError> {
        if self.full || self.entries + 80 >= ENTRIES {
            return self.status();
        }
        // Empty frames up to this picture's time; the first picture is frame 0.
        let slot = self.from.ms_since() as u64 * 1000 / SLOT;
        let empty = if self.pictures == 0 { 0 } else { (slot.saturating_sub(self.frames as u64) as usize).min(60) };
        let (w, h) = (self.settings.width as usize, self.settings.height as usize);
        self.quality = self.quality.min(quality);
        let n = jpeg.encode_at_head(luma, chroma, w, h, self.quality)?;
        if n > BIG {
            self.quality = self.quality.saturating_sub(5).max(LOWEST.min(quality));
        } else if n < SMALL {
            self.quality = self.quality.saturating_add(5).min(quality);
        }
        let start = HEAD_ROOM - 8 * (empty + 1);
        // to the next sector boundary, counting all the headers
        let length = (8 * (empty + 1) + n).next_multiple_of(512) - 8 * (empty + 1);
        let out = &mut jpeg.input[start..HEAD_ROOM + length];
        out[8 * (empty + 1) + n..].fill(0);
        for i in 0..=empty {
            out[8 * i..8 * i + 4].copy_from_slice(b"00dc");
            put(out, 8 * i + 4, if i == empty { length as u32 } else { 0 });
        }
        if !self.append(out)? {
            return self.status();
        }
        for _ in 0..empty {
            self.entry(0);
        }
        self.entry(length as u32);
        self.frames += empty as u32 + 1;
        self.pictures += 1;
        self.largest = self.largest.max(length as u32);
        self.status()
    }

    /// Adds sound.
    pub fn audio(&mut self, mut samples: &[i16]) -> Result<Status, AviError> {
        if self.settings.audio_rate.is_none() {
            return self.status();
        }
        while !samples.is_empty() && !self.full && self.entries + 80 < ENTRIES {
            let n = samples.len().min((SOUND - self.gathered) / 2);
            for (two, s) in self.buffers.chunk[8 + self.gathered..].chunks_exact_mut(2).zip(&samples[..n]) {
                two.copy_from_slice(&s.to_le_bytes());
            }
            self.gathered += 2 * n;
            samples = &samples[n..];
            if self.gathered == SOUND {
                self.sound_chunk()?;
            }
        }
        self.status()
    }

    fn sound_chunk(&mut self) -> Result<(), AviError> {
        let n = self.gathered;
        self.gathered = 0;
        self.buffers.chunk[..4].copy_from_slice(b"01wb");
        put(&mut self.buffers.chunk, 4, n as u32);
        let chunk = &self.buffers.chunk[..8 + n];
        let (file, full) = (self.file.as_mut().unwrap(), &mut self.full);
        if self.waits.time(|| write(file, chunk, full))? {
            self.end += 8 + n as u64;
            self.entry(n as u32 | AUDIO);
            self.samples += n as u64 / 2;
        }
        Ok(())
    }

    fn append(&mut self, chunk: &[u8]) -> Result<bool, AviError> {
        let (file, full) = (self.file.as_mut().unwrap(), &mut self.full);
        let ok = self.waits.time(|| write(file, chunk, full))?;
        if ok {
            self.end += chunk.len() as u64;
        }
        Ok(ok)
    }
    fn entry(&mut self, e: u32) {
        self.buffers.index[self.entries] = e;
        self.entries += 1;
    }

    /// Writes the last sound, the index and the header, and closes the file. `audio_rate`: the measured one ([`crate::mic::Mic::rate`]);
    /// the pictures are spread over the time the sound lasts.
    pub fn finish(mut self, audio_rate: Option<u32>) -> Result<Recorded, AviError> {
        let elapsed = self.from.ms_since();
        if self.gathered > 0 && !self.full {
            self.sound_chunk()?;
        }
        self.card.remove(&self.reserve)?;
        let rate = audio_rate.or(self.settings.audio_rate).unwrap_or(0);
        // The sound's length is the video's; without sound, the clock's. With the card full the sound was cut short: the
        // frames' own time then.
        let us = if self.full {
            self.frames as u64 * SLOT
        } else if self.samples > 0 && rate > 0 {
            self.samples * 1_000_000 / rate as u64
        } else {
            elapsed as u64 * 1000
        };
        // Sound that goes on after the last picture: empty frames to its end.
        let mut tail = [0u8; 8 * 60];
        let n = (us / SLOT).saturating_sub(self.frames as u64).min(60) as usize;
        if n > 0 && !self.full && self.pictures > 0 {
            tail.chunks_exact_mut(8).for_each(|c| c[..4].copy_from_slice(b"00dc"));
            self.file.as_mut().unwrap().seek(self.end)?;
            if self.append(&tail[..8 * n])? {
                for _ in 0..n {
                    self.entry(0);
                }
                self.frames += n as u32;
            }
        }
        let file = self.file.as_mut().unwrap();
        file.seek(self.end)?;
        file.truncate()?;
        // idx1: offsets count from the word "movi"
        let chunk = &mut self.buffers.chunk;
        let size = 16 * self.entries as u32;
        chunk[..4].copy_from_slice(b"idx1");
        put(chunk, 4, size);
        let (mut at, mut offset) = (8, 4u32);
        for &e in &self.buffers.index[..self.entries] {
            if at + 16 > 2048 {
                file.write(&chunk[..at])?;
                at = 0;
                crate::service();
            }
            chunk[at..at + 4].copy_from_slice(if e & AUDIO != 0 { b"01wb" } else { b"00dc" });
            let length = e & !AUDIO;
            put(chunk, at + 4, 0x10);
            put(chunk, at + 8, offset);
            put(chunk, at + 12, length);
            offset += 8 + length + (length & 1);
            at += 16;
        }
        file.write(&chunk[..at])?;
        let bytes = self.end + 8 + size as u64;
        self.header(bytes, rate, us)?;
        self.file.take().unwrap().close()?;
        Ok(Recorded { longest_write_ms: self.waits.longest, slow_writes: self.waits.slow,  frames: self.frames, pictures: self.pictures, ms: (us / 1000) as u32, bytes })
    }

    /// The header at the start of the file; `bytes` 0 while recording.
    fn header(&mut self, bytes: u64, rate: u32, us: u64) -> Result<(), AviError> {
        let (w, h) = (self.settings.width as u32, self.settings.height as u32);
        let sound = self.settings.audio_rate.is_some();
        let frame_us = if self.frames > 0 { (us / self.frames as u64).clamp(1, 10_000_000) as u32 } else { SLOT as u32 };
        let chunk = &mut self.buffers.chunk;
        chunk[..2048].fill(0);
        let tag = |b: &mut [u8], at: usize, t: &[u8]| b[at..at + t.len()].copy_from_slice(t);
        let hdrl_end = if sound { 312 } else { 212 };
        tag(chunk, 0, b"RIFF");
        put(chunk, 4, (bytes.max(DATA) - 8) as u32);
        tag(chunk, 8, b"AVI LIST");
        put(chunk, 16, hdrl_end as u32 - 20);
        tag(chunk, 20, b"hdrlavih");
        put(chunk, 28, 56);
        let avih = [frame_us, 0, 0, 0x10, self.frames, 0, 1 + sound as u32, self.largest, w, h];
        for (i, v) in avih.into_iter().enumerate() {
            put(chunk, 32 + 4 * i, v);
        }
        // the video stream
        tag(chunk, 88, b"LIST");
        put(chunk, 92, 116);
        tag(chunk, 96, b"strlstrh");
        put(chunk, 104, 56);
        tag(chunk, 108, b"vidsMJPG");
        for (at, v) in [(128, frame_us), (132, 1_000_000), (140, self.frames), (144, self.largest), (148, u32::MAX), (160, w | h << 16)] {
            put(chunk, at, v);
        }
        tag(chunk, 164, b"strf");
        put(chunk, 168, 40);
        for (at, v) in [(172, 40), (176, w), (180, h), (184, 1 | 24 << 16), (192, w * h * 3)] {
            put(chunk, at, v);
        }
        tag(chunk, 188, b"MJPG");
        if sound {
            tag(chunk, 212, b"LIST");
            put(chunk, 216, 92);
            tag(chunk, 220, b"strlstrh");
            put(chunk, 228, 56);
            tag(chunk, 232, b"auds");
            for (at, v) in [(252, 2), (256, 2 * rate), (264, self.samples as u32), (268, SOUND as u32), (272, u32::MAX), (276, 2)] {
                put(chunk, at, v);
            }
            tag(chunk, 288, b"strf");
            put(chunk, 292, 16);
            for (at, v) in [(296, 1 | 1 << 16), (300, rate), (304, 2 * rate), (308, 2 | 16 << 16)] {
                put(chunk, at, v);
            }
        }
        tag(chunk, hdrl_end, b"JUNK");
        put(chunk, hdrl_end + 4, (DATA as usize - 12 - hdrl_end - 8) as u32);
        let file = self.file.as_mut().unwrap();
        file.seek(0)?;
        file.write(&chunk[..2048])?;
        chunk[..2048].fill(0);
        tag(chunk, 2036, b"LIST");
        put(chunk, 2040, if bytes > 0 { (self.end - DATA + 4) as u32 } else { 0 });
        tag(chunk, 2044, b"movi");
        file.write(&chunk[..2048])?;
        Ok(())
    }
}

/// Writes a chunk; a full card is remembered, not an error.
fn write(file: &mut File<'_>, chunk: &[u8], full: &mut bool) -> Result<bool, AviError> {
    match file.write(chunk) {
        Ok(()) => Ok(true),
        Err(CardError::Full) => {
            *full = true;
            Ok(false)
        }
        Err(e) => Err(e.into()),
    }
}

impl Drop for Recorder<'_> {
    /// Not finished, or without a picture: nothing is left on the card of a film that cannot be played. One that broke off later stays: its
    /// pictures up to the last time it was made safe are there.
    fn drop(&mut self) {
        let unfinished = self.file.take().is_some();
        if unfinished {
            let _ = self.card.remove(&self.reserve);
        }
        if self.pictures == 0 || unfinished && self.synced == 0 {
            let _ = self.card.remove(&self.path);
        }
        TAKEN.store(false, Relaxed);
    }
}
