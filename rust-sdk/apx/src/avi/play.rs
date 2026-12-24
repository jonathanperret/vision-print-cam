//! The player. It walks the chunks of `movi` with two positions, one for the pictures and one for the sound, each with its own open
//! file, so neither seeks backwards while it plays. [`Player::seek`] goes by marks (where a stream is after so much of it), made
//! from the file's index at the first seek, or without one by walking the chunks as far as asked.
use super::{AviError, le16, le32};
use crate::card::{Card, CardError, File};
use crate::jpeg::{IN_BYTES, Jpeg, Picture, Rect};
use crate::sys;
use crate::time::Instant;
use alloc::{vec, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Samples in a block of the speaker's.
const BLOCK: usize = 4096;
/// Samples the DAC must have taken of a stream (2 ms) before the next block is queued.
const STARTED: u64 = 32;

#[repr(C, align(32))]
struct Blocks([[u8; 2 * BLOCK]; 2]);
static mut BLOCKS: Blocks = Blocks([[0; 2 * BLOCK]; 2]);
static TAKEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug)]
pub struct AviInfo {
    pub width: u32,
    pub height: u32,
    /// As the header says; 0 in a file that was not closed.
    pub frames: u32,
    pub ms: u32,
    /// The sound's rate, if it can be played.
    pub audio_rate: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState {
    /// A new picture is in the buffer.
    Frame,
    Waiting,
    Paused,
    Ended,
}

/// Frames between two marks of the pictures; chunks of sound between two of its.
const FRAMES_A_MARK: u32 = 20;
const CHUNKS_A_MARK: u32 = 8;

/// What [`Player::seek`] goes by.
#[derive(Default)]
struct Marks {
    /// Of each stream, at some of its chunks: what is before it (frames, samples), and where its header is.
    video: Vec<(u32, u32)>,
    sound: Vec<(u32, u32)>,
    /// What has been mapped so far.
    frames: u32,
    samples: u32,
    sound_chunks: u32,
    /// Where walking goes on, and whether the whole film is mapped.
    at: u64,
    whole: bool,
}

impl Marks {
    fn add(&mut self, id: &[u8], header: u64, length: u32, video: [u8; 2], sound: Option<([u8; 2], u32)>) {
        if id[..2] == video && (&id[2..] == b"dc" || &id[2..] == b"db") {
            if self.frames % FRAMES_A_MARK == 0 {
                self.video.push((self.frames, header as u32));
            }
            self.frames += 1;
        } else if let Some((stream, channels)) = sound
            && id[..2] == stream
            && &id[2..] == b"wb"
        {
            if self.sound_chunks % CHUNKS_A_MARK == 0 {
                self.sound.push((self.samples, header as u32));
            }
            self.sound_chunks += 1;
            self.samples += length / (2 * channels);
        }
    }
}

/// The last mark at or before `count`.
fn mark(marks: &[(u32, u32)], count: u32) -> (u32, u32) {
    marks[marks.partition_point(|m| m.0 <= count).saturating_sub(1)]
}

/// Maps the film from its `idx1`, after `movi`. `false` if there is none that fits the file.
fn read_index(
    file: &mut File<'_>,
    movi: (u64, u64),
    marks: &mut Marks,
    video: [u8; 2],
    sound: Option<([u8; 2], u32)>,
) -> Result<bool, CardError> {
    let at = movi.1 + (movi.1 & 1);
    let Some((id, length, _)) = chunk_at(file, at)? else { return Ok(false) };
    if &id != b"idx1" || length < 16 || at + 8 + length > file.len() {
        return Ok(false);
    }
    let mut piece = vec![0u8; 4096];
    let (mut done, mut base) = (0, None);
    while done + 16 <= length {
        crate::service();
        file.seek(at + 8 + done)?;
        let n = file.read(&mut piece[..(length - done).min(4096) as usize])? / 16 * 16;
        if n == 0 {
            return Ok(false);
        }
        for e in piece[..n].chunks_exact(16) {
            let offset = le32(e, 8) as u64;
            // offsets count from the word "movi", or in some files from the start of the file
            if base.is_none() {
                for from in [movi.0 - 4, 0] {
                    if chunk_at(file, from + offset)?.is_some_and(|c| c.0 == e[..4]) {
                        base = Some(from);
                        break;
                    }
                }
            }
            let Some(base) = base else { return Ok(false) };
            marks.add(&e[..4], base + offset, le32(e, 12), video, sound);
        }
        done += n as u64;
    }
    marks.whole = true;
    Ok(true)
}

/// One position in `movi`.
struct Cursor<'c> {
    file: File<'c>,
    at: u64,
    end: u64,
    stream: [u8; 2],
}

impl Cursor<'_> {
    /// The next chunk of this stream whose kind `wanted` accepts: where its data is and how long. `None` at the end, or where the
    /// file stops making sense.
    fn next(&mut self, wanted: fn(&[u8]) -> bool) -> Result<Option<(u64, u32)>, CardError> {
        while self.at + 8 <= self.end {
            let mut head = [0u8; 12];
            self.file.seek(self.at)?;
            let n = self.file.read(&mut head)?;
            if n < 8 {
                break;
            }
            let length = le32(&head, 4);
            if &head[..4] == b"LIST" && n == 12 && &head[8..] == b"rec " {
                self.at += 12;
                continue;
            }
            let data = self.at + 8;
            if length as u64 > self.end - data {
                break;
            }
            self.at = data + length as u64 + (length & 1) as u64;
            if head[..2] == self.stream && wanted(&head[2..4]) {
                return Ok(Some((data, length)));
            }
        }
        self.at = self.end;
        Ok(None)
    }
}

struct Sound<'c> {
    cursor: Cursor<'c>,
    /// What is left of the current chunk.
    pos: u64,
    left: u32,
    rate: u32,
    channels: u32,
    blocks: &'static mut Blocks,
    /// Of each block: its first sample's number in the file and its samples (0: empty).
    start: [u64; 2],
    length: [usize; 2],
    /// The block to hand over next.
    next: usize,
    /// Samples read from the file, and the number of the first sample of the running stream.
    read: u64,
    base: u64,
    running: bool,
    done: bool,
    /// Ran out before the end, and the times it then had to be started again.
    ran_out: bool,
    dry: u32,
}

impl Sound<'_> {
    /// Fills block `n` from the file, after the `kept` samples at its start (the last ones read). It is left empty at the end of
    /// the sound.
    fn fill(&mut self, n: usize, kept: usize) -> Result<(), CardError> {
        let want = 2 * (BLOCK - kept);
        let at = 2 * kept;
        let mut got = 0;
        while got < want {
            if self.left == 0 {
                match self.cursor.next(|k| k == b"wb")? {
                    Some((pos, length)) => (self.pos, self.left) = (pos, length),
                    None => break,
                }
                continue;
            }
            let take = (self.left as usize).min(want - got);
            self.cursor.file.seek(self.pos)?;
            let r = self.cursor.file.read(&mut self.blocks.0[n][at + got..at + got + take])?;
            if r == 0 {
                self.left = 0;
                break;
            }
            got += r;
            self.pos += r as u64;
            self.left -= r as u32;
        }
        let b = &mut self.blocks.0[n][at..];
        let mut samples = got / 2;
        if self.channels == 2 {
            samples /= 2;
            for i in 0..samples {
                let l = i16::from_le_bytes([b[4 * i], b[4 * i + 1]]) as i32;
                let r = i16::from_le_bytes([b[4 * i + 2], b[4 * i + 3]]) as i32;
                b[2 * i..2 * i + 2].copy_from_slice(&(((l + r) / 2) as i16).to_le_bytes());
            }
        }
        self.start[n] = self.read.saturating_sub(kept as u64);
        self.read += samples as u64;
        // the DMA takes whole 32-byte lines
        let samples = kept + samples;
        let bytes = (2 * samples).next_multiple_of(32);
        self.blocks.0[n][2 * samples..bytes].fill(0);
        self.length[n] = bytes / 2;
        Ok(())
    }

    /// Samples of the file heard so far.
    fn heard(&self) -> u64 {
        if !self.running {
            return self.base;
        }
        let mut info: sys::apx_audio_info = unsafe { core::mem::zeroed() };
        // polled first: `bytes` counts a block as soon as it is queued, `remaining` only from a poll
        unsafe {
            sys::apx_audio_poll();
            sys::apx_audio_get_info(&mut info);
        }
        self.base + (info.bytes as u64 / 2).saturating_sub(info.remaining as u64)
    }

    fn pcm(&self, n: usize, from: usize) -> *const i16 {
        self.blocks.0[n][2 * from..].as_ptr().cast()
    }

    /// Keeps the speaker fed; `done` when the sound has been played to its end.
    fn pump(&mut self) -> Result<(), CardError> {
        unsafe { sys::apx_audio_poll() };
        if self.done {
            return Ok(());
        }
        if self.running && unsafe { sys::apx_audio_stream_active() } == 0 {
            // ran out: everything handed over has been played
            self.running = false;
            self.ran_out = true;
            let other = self.next ^ 1;
            self.base = self.start[other] + self.length[other] as u64;
        }
        if !self.running {
            let n = self.next;
            // never filled, or played already
            if self.length[n] == 0 || self.start[n] < self.start[n ^ 1] {
                self.fill(n, 0)?;
            }
            if self.length[n] == 0 {
                self.done = true;
            } else if unsafe { sys::apx_audio_stream_start(self.pcm(n, 0), 2 * self.length[n], self.rate) } == 0 {
                (self.base, self.running) = (self.start[n], true);
                self.next ^= 1;
                self.fill(self.next, 0)?;
                // not the end of the sound, then: it had run dry
                if core::mem::take(&mut self.ran_out) {
                    self.dry += 1;
                }
            }
        } else if unsafe { sys::apx_audio_stream_ready() } != 0 && self.heard() >= self.base + STARTED {
            // Not before the DAC is seen to be at work: a block queued right after the start gives the first one its length,
            // and a first block shortened by `resume` then runs past its end (heard on the camera as a burst of noise).
            // The block not playing: fill it, unless that was done and it was not handed over.
            let n = self.next;
            if self.start[n] < self.start[n ^ 1] || self.length[n] == 0 {
                self.fill(n, 0)?;
            }
            self.queue();
        }
        Ok(())
    }

    fn queue(&mut self) {
        let n = self.next;
        if self.length[n] > 0 && unsafe { sys::apx_audio_stream_queue(self.pcm(n, 0), 2 * self.length[n]) } == 0 {
            self.next ^= 1;
        }
    }

    fn pause(&mut self) {
        let heard = self.heard();
        unsafe { sys::apx_audio_stop() };
        (self.base, self.running, self.ran_out) = (heard, false, false);
    }

    /// Goes on from `self.base`, within one of the two blocks, with both made whole again first: a first block of a few samples
    /// would leave no time to hand over the next one.
    fn resume(&mut self) -> Result<(), CardError> {
        let at = self.base;
        let Some(n) = (0..2).find(|&n| (self.start[n]..self.start[n] + self.length[n] as u64).contains(&at)) else {
            return Ok(()); // at the very end of what was read: `pump` goes on from there
        };
        // from a whole 32-byte line
        let from = (at - self.start[n]) as usize & !15;
        let o = n ^ 1;
        let left = self.length[n] - from;
        let after = if self.start[o] > self.start[n] { self.length[o] } else { 0 };
        // what is left moves to the start of the block, and is made up from the other one, then from the file
        let [first, second] = &mut self.blocks.0;
        let (b, other) = if n == 0 { (first, second) } else { (second, first) };
        b.copy_within(2 * from..2 * self.length[n], 0);
        let taken = after.min(BLOCK - left);
        b[2 * left..2 * (left + taken)].copy_from_slice(&other[..2 * taken]);
        other.copy_within(2 * taken..2 * after, 0);
        let start = self.start[n] + from as u64;
        if after > 0 {
            (self.start[n], self.length[n]) = (start, left + taken);
            self.fill(o, after - taken)?;
        } else {
            self.fill(n, left)?;
            self.start[n] = start;
            self.fill(o, 0)?;
        }
        if unsafe { sys::apx_audio_stream_start(self.pcm(n, 0), 2 * self.length[n], self.rate) } == 0 {
            (self.base, self.running) = (start, true);
            self.next = o; // `pump` queues it
        }
        crate::println!(
            "apx: avi: resume: {left} samples were left of a block, starting with {}; {} underruns, ran dry {} times",
            self.length[n],
            unsafe { sys::apx_audio_stream_underruns() },
            self.dry
        );
        Ok(())
    }
}

pub struct Player<'c> {
    video: Cursor<'c>,
    sound: Option<Sound<'c>>,
    info: AviInfo,
    frame_us: u64,
    /// Frames taken from the file.
    frames: u64,
    /// The time when `from` was taken, for when no sound leads.
    base_us: u64,
    from: Instant,
    paused: bool,
    shown: bool,
    video_done: bool,
    /// Pictures that did not decode.
    bad: u32,
    movi: (u64, u64),
    marks: Marks,
}

struct Head {
    info: AviInfo,
    frame_us: u64,
    movi: (u64, u64),
    video: [u8; 2],
    /// Stream, rate and channels.
    sound: Option<([u8; 2], u32, u32)>,
}

/// A chunk's name and length, and for a list its kind.
fn chunk_at(file: &mut File<'_>, at: u64) -> Result<Option<([u8; 4], u64, [u8; 4])>, CardError> {
    let mut h = [0u8; 12];
    file.seek(at)?;
    let n = file.read(&mut h)?;
    let kind = if n == 12 { [h[8], h[9], h[10], h[11]] } else { [0; 4] };
    Ok((n >= 8).then(|| ([h[0], h[1], h[2], h[3]], le32(&h, 4) as u64, kind)))
}

/// Reads the header: the `avih` of the `hdrl` list and the start of each of its `strl` lists, and where `movi` is.
fn header(file: &mut File<'_>) -> Result<Head, AviError> {
    let mut top = [0u8; 12];
    if file.read(&mut top)? < 12 || &top[..4] != b"RIFF" || &top[8..] != b"AVI " {
        return Err(AviError::NotAvi);
    }
    let total = file.len();
    let (mut at, mut hdrl, mut movi) = (12u64, None, None);
    for _ in 0..64 {
        let Some((id, length, kind)) = chunk_at(file, at)? else { break };
        if &id == b"LIST" && &kind == b"hdrl" {
            hdrl = Some((at + 12, (at + 8 + length).min(total)));
        } else if &id == b"LIST" && &kind == b"movi" {
            // A file that was not closed says 0: to the end of the file.
            let end = if length < 4 { total } else { (at + 8 + length).min(total) };
            movi = Some((at + 12, end));
            break;
        }
        at += 8 + length + (length & 1);
    }
    let (Some((mut at, hdrl_end)), Some(movi)) = (hdrl, movi) else { return Err(AviError::NotAvi) };
    let mut head = Head {
        info: AviInfo { width: 0, height: 0, frames: 0, ms: 0, audio_rate: None },
        frame_us: 0,
        movi,
        video: [0; 2],
        sound: None,
    };
    let (mut stream, mut found, mut avih_us) = (0u8, false, 0);
    let mut work = [0u8; 192];
    for _ in 0..32 {
        if at + 8 > hdrl_end {
            break;
        }
        let Some((id, length, kind)) = chunk_at(file, at)? else { break };
        // the start of the chunk's data
        file.seek(at + 8)?;
        let n = file.read(&mut work[..length.min(192) as usize])?;
        let body = &work[..n];
        if &id == b"avih" {
            avih_us = le32(body, 0);
            (head.info.width, head.info.height, head.info.frames) = (le32(body, 32), le32(body, 36), le32(body, 16));
        } else if &id == b"LIST" && &kind == b"strl" {
            // strh, then strf
            let strh_length = le32(body, 8) as usize;
            if body.get(4..8) == Some(b"strh") && strh_length <= body.len().saturating_sub(12) {
                let strh = &body[12..12 + strh_length];
                let strf = body.get(12 + strh_length + (strh_length & 1) + 8..).unwrap_or(&[]);
                let name = [b'0' + stream / 10, b'0' + stream % 10];
                match strh.get(..4) {
                    Some(b"vids") if !found => {
                        found = true;
                        head.video = name;
                        let (scale, rate) = (le32(strh, 20), le32(strh, 24));
                        if rate > 0 {
                            head.frame_us = scale as u64 * 1_000_000 / rate as u64;
                        }
                        if le32(strh, 32) > 0 {
                            head.info.frames = le32(strh, 32);
                        }
                    }
                    Some(b"auds") if head.sound.is_none() => {
                        let (format, channels, rate, bits) = (le16(strf, 0), le16(strf, 2) as u32, le32(strf, 4), le16(strf, 14));
                        // a measured rate, a little off, is played at the nominal one
                        let near = [8000u32, 16_000, 32_000].into_iter().find(|n| rate.abs_diff(*n) < n / 20);
                        if format == 1 && bits == 16 && (1..=2).contains(&channels) {
                            head.sound = near.map(|near| (name, near, channels));
                        }
                    }
                    _ => {}
                }
            }
            stream = (stream + 1).min(99);
        }
        at += 8 + length + (length & 1);
    }
    if !found {
        return Err(AviError::NotAvi);
    }
    if head.frame_us == 0 {
        head.frame_us = avih_us as u64;
    }
    if head.frame_us == 0 {
        head.frame_us = 83_333;
    }
    head.frame_us = head.frame_us.clamp(1000, 10_000_000);
    head.info.ms = (head.info.frames as u64 * head.frame_us / 1000).min(u32::MAX as u64) as u32;
    head.info.audio_rate = head.sound.map(|s| s.1);
    Ok(head)
}

impl<'c> Player<'c> {
    /// Opens the file and reads its header. It plays from the first [`poll`](Self::poll) on.
    pub fn open(card: &'c Card, path: &str) -> Result<Player<'c>, AviError> {
        if TAKEN.load(Relaxed) {
            return Err(AviError::InUse);
        }
        let mut file = card.open(path)?;
        let head = header(&mut file)?;
        let (at, end) = head.movi;
        let video = Cursor { file, at, end, stream: head.video };
        let sound = match head.sound {
            Some((stream, rate, channels)) if unsafe { sys::apx_audio_init() } == 0 => {
                let file = card.open(path)?;
                // SAFETY: TAKEN, set below, makes this the only reference.
                let blocks = unsafe { &mut *&raw mut BLOCKS };
                let cursor = Cursor { file, at, end, stream };
                Some(Sound { cursor, pos: 0, left: 0, rate, channels, blocks, start: [0; 2], length: [0; 2], next: 0, read: 0, base: 0, running: false, done: false, ran_out: false, dry: 0 })
            }
            _ => None,
        };
        TAKEN.store(true, Relaxed);
        #[cfg(feature = "sound")]
        crate::sound::lend(true);
        Ok(Player { video, sound, info: head.info, frame_us: head.frame_us, frames: 0, base_us: 0, from: Instant::now(), paused: false, shown: false, video_done: false, bad: 0, movi: head.movi, marks: Marks::default() })
    }

    pub fn info(&self) -> AviInfo {
        self.info
    }
    /// Where it is.
    pub fn ms(&self) -> u32 {
        (self.now_us() / 1000) as u32
    }
    /// Pictures that did not decode.
    pub fn bad(&self) -> u32 {
        self.bad
    }
    /// 0..=100; the speaker's level, which stays for the program's other sounds.
    pub fn volume(&mut self, percent: u32) {
        unsafe { sys::apx_audio_volume(percent.min(100)) };
    }

    /// The film's length: the header's, or for a film that was not closed, what walking it finds.
    pub fn length_ms(&mut self) -> Result<u32, AviError> {
        if self.info.ms == 0 {
            self.map(u32::MAX, u32::MAX)?;
            self.info.ms = (self.marks.frames as u64 * self.frame_us / 1000) as u32;
        }
        Ok(self.info.ms)
    }

    /// Maps the film up to these.
    fn map(&mut self, frame: u32, sample: u32) -> Result<(), CardError> {
        let video = self.video.stream;
        let sound = self.sound.as_ref().map(|s| (s.cursor.stream, s.channels));
        if self.marks.at == 0 {
            self.marks.at = self.movi.0;
            if read_index(&mut self.video.file, self.movi, &mut self.marks, video, sound)? {
                return Ok(());
            }
            self.marks = Marks { at: self.movi.0, ..Marks::default() };
        }
        let mut n = 0u32;
        while !self.marks.whole && (self.marks.frames <= frame || sound.is_some() && self.marks.samples <= sample) {
            let at = self.marks.at;
            let Some((id, length, kind)) = (if at + 8 <= self.movi.1 { chunk_at(&mut self.video.file, at)? } else { None }) else {
                self.marks.whole = true;
                break;
            };
            if &id == b"LIST" && &kind == b"rec " {
                self.marks.at += 12;
                continue;
            }
            if length > self.movi.1 - at - 8 {
                self.marks.whole = true;
                break;
            }
            self.marks.add(&id, at, length as u32, video, sound);
            self.marks.at = at + 8 + length + (length & 1);
            n += 1;
            if n % 64 == 0 {
                crate::service();
            }
        }
        Ok(())
    }

    /// Goes to this time of the film, or as near its end as there is a picture: the next [`poll`](Self::poll) gives the picture
    /// there, also while paused, and play goes on from there, the sound too. Returns where it is.
    pub fn seek(&mut self, ms: u32) -> Result<u32, AviError> {
        let rate = self.sound.as_ref().map_or(0, |s| s.rate as u64);
        let samples_at = |frame: u32| (frame as u64 * self.frame_us * rate / 1_000_000).min(u32::MAX as u64) as u32;
        let mut frame = (ms as u64 * 1000 / self.frame_us).min(u32::MAX as u64 - 1) as u32;
        let sample = samples_at(frame);
        self.map(frame, sample)?;
        if self.marks.frames == 0 {
            return Ok(self.ms());
        }
        frame = frame.min(self.marks.frames - 1);
        let sample = (frame as u64 * self.frame_us * rate / 1_000_000) as u32;

        let (before, header) = mark(&self.marks.video, frame);
        (self.video.at, self.video.end) = (header as u64, self.movi.1);
        for _ in before..frame {
            self.video.next(|k| k == b"dc" || k == b"db")?;
        }
        (self.frames, self.shown, self.video_done) = (frame as u64, false, false);
        (self.base_us, self.from) = (frame as u64 * self.frame_us, Instant::now());

        let marks = &self.marks;
        if let Some(s) = &mut self.sound {
            if s.running {
                unsafe { sys::apx_audio_stop() };
            }
            (s.running, s.ran_out, s.next, s.start, s.length) = (false, false, 0, [0; 2], [0; 2]);
            (s.read, s.base, s.left, s.done) = (sample as u64, sample as u64, 0, false);
            s.cursor.at = self.movi.1;
            if !marks.sound.is_empty() {
                let (mut before, header) = mark(&marks.sound, sample);
                s.cursor.at = header as u64;
                while let Some((pos, length)) = s.cursor.next(|k| k == b"wb")? {
                    let n = length / (2 * s.channels);
                    if before + n > sample {
                        let skip = (sample - before) * 2 * s.channels;
                        (s.pos, s.left) = (pos + skip as u64, length - skip);
                        break;
                    }
                    before += n;
                }
            }
        }
        Ok((self.base_us / 1000) as u32)
    }

    /// For a look at the pictures alone: the speaker is not touched.
    pub fn without_sound(&mut self) {
        self.sound = None;
    }

    fn now_us(&self) -> u64 {
        match &self.sound {
            Some(s) if !s.done => s.heard() * 1_000_000 / s.rate as u64,
            _ if self.paused => self.base_us,
            _ => self.base_us + self.from.ms_since() as u64 * 1000,
        }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn pause(&mut self, pause: bool) {
        if pause == self.paused {
            return;
        }
        let now = self.now_us();
        self.paused = pause;
        (self.base_us, self.from) = (now, Instant::now());
        if let Some(s) = &mut self.sound
            && !s.done
        {
            if pause {
                s.pause();
            } else if s.read > 0 {
                if let Err(e) = s.resume() {
                    crate::println!("apx: avi: sound not resumed: {e:?}");
                }
            }
        }
    }

    /// Feeds the speaker, and puts the picture that is due into `rect` of `picture`. Call it with [`crate::service`], often.
    pub fn poll(&mut self, jpeg: &mut Jpeg, picture: &mut Picture, rect: Rect) -> Result<PlayState, AviError> {
        if self.paused && self.shown {
            return Ok(PlayState::Paused);
        }
        if !self.paused
            && let Some(s) = &mut self.sound
            && !s.done
        {
            s.pump()?;
            if s.done {
                // pictures may go on: by the clock from here
                (self.base_us, self.from) = (s.heard() * 1_000_000 / s.rate as u64, Instant::now());
            }
        }
        let due = self.now_us() / self.frame_us;
        if self.video_done {
            let heard = self.sound.as_ref().is_none_or(|s| s.done);
            return Ok(if heard && due >= self.frames { PlayState::Ended } else { PlayState::Waiting });
        }
        if self.shown && due < self.frames {
            return Ok(PlayState::Waiting);
        }
        // The latest picture that is due; the ones before are skipped.
        let mut latest = None;
        let mut steps = 0;
        while (self.frames <= due || !self.shown && latest.is_none()) && steps < 64 {
            let Some((pos, length)) = self.video.next(|k| k == b"dc" || k == b"db")? else {
                self.video_done = true;
                break;
            };
            self.frames += 1;
            steps += 1;
            if length > 0 && length as usize <= IN_BYTES {
                latest = Some((pos, length as usize));
            }
        }
        let Some((pos, length)) = latest else { return Ok(PlayState::Waiting) };
        self.video.file.seek(pos)?;
        let n = self.video.file.read(&mut jpeg.input()[..length])?;
        match jpeg.decode_loaded(n, picture, rect) {
            Ok(()) => {
                self.shown = true;
                Ok(PlayState::Frame)
            }
            Err(e) => {
                self.bad += 1;
                if self.bad == 1 {
                    crate::println!("apx: avi: picture {}: {}", self.frames, e.text());
                }
                Ok(PlayState::Waiting)
            }
        }
    }
}

impl Drop for Player<'_> {
    fn drop(&mut self) {
        if let Some(s) = &self.sound {
            crate::println!("apx: avi: sound over: {} underruns, ran dry {} times", unsafe { sys::apx_audio_stream_underruns() }, s.dry);
            unsafe { sys::apx_audio_stop() };
        }
        #[cfg(feature = "sound")]
        crate::sound::lend(false);
        TAKEN.store(false, Relaxed);
    }
}
