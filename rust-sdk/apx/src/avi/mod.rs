//! AVI files of motion JPEG with 16-bit PCM sound: a recorder and a player. Feature `avi`; the program's Makefile builds `audio.c`
//! (and lists `apx/src/avi/*.rs` among its Rust sources). Emulator only so far.
//! Link with `apx.ld`.
//!
//! Recording: the program brings the pictures ([`crate::camera::Camera::poll_video`]) and the sound ([`crate::mic`]).
//! ```ignore
//! let mut rec = Recorder::create(&card, "/VIDEO/MOV00001.AVI", &Settings { width: 640, height: 480, audio_rate: Some(16_000), max_ms: None })?;
//! camera.set_longest_exposure(Some(6));                           // less blur, 16 pictures a second; None afterwards
//! mic.start(16_000)?;                                             // after `create`, so that sound and pictures start together
//! let status = loop {
//!     apx::service();
//!     let mut status = Status::Recording;
//!     if let Some(frame) = camera.poll_video() {
//!         status = rec.video(&mut jpeg, frame.luma(), frame.chroma(), 60)?;
//!     }
//!     if let Some(latest) = camera.latest() {                     // the screen, when it is free: with a red dot
//!         board.display.present_latest(&latest, true, None);      // (or `VideoFrame::preview`, to draw on it first)
//!     }
//!     let n = mic.read(&mut samples);
//!     let heard = rec.audio(&samples[..n])?;
//!     if status != Status::Recording || heard != Status::Recording || stop_pressed() { break status; }
//! };
//! mic.finish();                                                   // waits for the block being filled: then read the rest
//! while mic.available() > 0 {
//!     let n = mic.read(&mut samples);
//!     rec.audio(&samples[..n])?;
//! }
//! rec.finish(Some(mic.rate()))?;          // the index and the header: always, whatever the status
//! ```
//! The microphone hands sound over a quarter of a second at a time, hence one `start` and `finish` for each file.
//!
//! [`Status::PieceDone`]: the time of [`Settings::max_ms`] is up (loop recording), or the file is as long as one can be (32000
//! chunks, about 19 minutes; 1 GB): finish it and start the next. [`Status::CardFull`]: finish it; room for the index was set aside
//! (`RESERVE.TMP` beside the video, gone after `finish`), and a chunk that did not fit is cut off. Which old pieces to delete is the
//! program's business. The directory must exist. A file cut off by a power loss has no index: computers play it, what was written
//! in its last ten seconds may be missing.
//!
//! Playing:
//! ```ignore
//! let mut player = Player::open(&card, "/VIDEO/MOV00001.AVI")?;
//! loop {
//!     apx::service();
//!     match player.poll(&mut jpeg, &mut picture, Rect::SCREEN)? {
//!         PlayState::Frame => { board.display.present_picture(&picture); }
//!         PlayState::Waiting | PlayState::Paused => {}
//!         PlayState::Ended => break,
//!     }                                    // player.pause(true / false) for a key
//! }
//! ```
//! The sound leads and the pictures follow, frames being skipped when the card or the decoder is late. The player takes the speaker
//! from [`crate::sound`] while it exists. It plays what the recorder writes and the usual MJPEG AVI files: pictures of up to 256 KB
//! that the hardware decoder takes (baseline 4:2:0 or 4:2:2 with their tables, up to 2048 x 1536), PCM sound of 16 bits, mono or
//! stereo, at 8, 16 or 32 kHz (other sound is not heard). Every length read from the file is checked: a bad file ends early or
//! gives [`AviError`], nothing else.
//!
//! **Memory:** recorder 132 KB (from the heap, while it exists), player 16 KB, besides [`crate::jpeg`]'s 690 KB and, when
//! recording, [`crate::mic`]'s 64 KB and the camera's two 450 KB pictures, the second of them from the heap (kept).
//! **With the rest:** not during a print job; the USB disk must not have the card. Neither borrows the [`Jpeg`](crate::jpeg::Jpeg)
//! between calls, but the recorder writes from its input buffer and the player reads into it.
//!
//! **The card.** The one-bit card driver writes 1.2 to 1.9 MB/s (appotech-sdk/research/sd.md); 733 KB/s was measured on this
//! camera for the card as a USB disk. The recorder steers the quality so that a picture stays near 30 KB: at 16 a second
//! (an exposure cap of 6) that is about 500 KB/s, and 32 KB/s of sound. While a write runs the capture goes on and the sound is
//! kept; a picture that comes while the program is busy is skipped.
//!
//! **The file's rate** is 20 a second whatever the sensor's: a frame without a picture is an empty chunk, which players show as the
//! one before. (The stock firmware's player does not open a file of 11 to 17 frames a second, the sensor's rate included: it sets
//! a timer from `dwMicroSecPerFrame`, which fails below about 17 Hz, 0x020448c4..0x02044920.)
use crate::card::CardError;

mod play;
mod record;
pub use play::{AviInfo, PlayState, Player};
pub use record::{Recorded, Recorder, Settings, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AviError {
    Card(CardError),
    /// A picture could not be encoded or decoded.
    Jpeg(crate::jpeg::JpegError),
    /// Not an AVI file, or one without pictures.
    NotAvi,
    /// Another recorder or player exists.
    InUse,
    /// The heap has no room for the recorder's buffers.
    Memory,
}

impl From<CardError> for AviError {
    fn from(e: CardError) -> AviError {
        AviError::Card(e)
    }
}
impl From<crate::jpeg::JpegError> for AviError {
    fn from(e: crate::jpeg::JpegError) -> AviError {
        AviError::Jpeg(e)
    }
}

fn le32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}
fn le16(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |v| u16::from_le_bytes([v[0], v[1]]))
}
