//! What `apx`'s player needs of `apx`: a card with one file in memory, a decoder that does nothing.
use alloc::vec::Vec;

pub fn service() {
    jt5295::service::poll();
    crate::sound::pump();
}

pub mod time {
    #[derive(Clone, Copy)]
    pub struct Instant(u32);
    impl Instant {
        pub fn now() -> Self {
            Instant(jt5295::time::ticks())
        }
        pub fn ms_since(self) -> u32 {
            ((jt5295::time::ticks() - self.0) as u64 * 1000 / 32768) as u32
        }
    }
    pub use jt5295::time::*;
}

pub mod card {
    use alloc::vec::Vec;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct CardError;
    pub struct Card(pub Vec<u8>);
    pub struct File<'c>(&'c [u8], usize);
    impl Card {
        pub fn open(&self, _: &str) -> Result<File<'_>, CardError> {
            Ok(File(&self.0, 0))
        }
    }
    impl File<'_> {
        pub fn seek(&mut self, to: u64) -> Result<(), CardError> {
            self.1 = to as usize;
            Ok(())
        }
        pub fn len(&self) -> u64 {
            self.0.len() as u64
        }
        pub fn read(&mut self, out: &mut [u8]) -> Result<usize, CardError> {
            let from = self.0.get(self.1..).unwrap_or(&[]);
            let n = from.len().min(out.len());
            out[..n].copy_from_slice(&from[..n]);
            self.1 += n;
            Ok(n)
        }
    }
}
pub use card::Card;

pub mod jpeg {
    pub const IN_BYTES: usize = 64;
    pub struct Jpeg;
    pub struct Picture;
    #[derive(Clone, Copy)]
    pub struct Rect;
    impl Jpeg {
        pub fn input(&mut self) -> &mut [u8] {
            &mut []
        }
        pub fn decode_loaded(&mut self, _: usize, _: &mut Picture, _: Rect) -> Result<(), JpegError> {
            Ok(())
        }
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct JpegError;
    impl JpegError {
        pub fn text(&self) -> &'static str {
            ""
        }
    }
}
pub use jpeg::{Jpeg, Picture, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AviError {
    Card(card::CardError),
    NotAvi,
    InUse,
}
impl From<card::CardError> for AviError {
    fn from(e: card::CardError) -> AviError {
        AviError::Card(e)
    }
}
pub fn le32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}
pub fn le16(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |v| u16::from_le_bytes([v[0], v[1]]))
}

fn chunk(to: &mut Vec<u8>, name: &[u8], data: &[u8]) {
    to.extend_from_slice(name);
    to.extend_from_slice(&(data.len() as u32).to_le_bytes());
    to.extend_from_slice(data);
}
/// 20 empty pictures a second and `samples` of sound at 16 kHz: the ramp 1 to 1000.
pub fn film_file(samples: usize) -> Vec<u8> {
    let words = |v: &[u32]| v.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
    let list = |kind: &[u8], body: &[u8]| {
        let mut l = kind.to_vec();
        l.extend_from_slice(body);
        l
    };
    let frames = samples as u32 / 800;
    let mut hdrl = b"hdrl".to_vec();
    chunk(&mut hdrl, b"avih", &words(&[50_000, 0, 0, 0, frames, 0, 2, 0, 640, 480, 0, 0, 0, 0]));
    let mut strl = Vec::new();
    chunk(&mut strl, b"strh", &list(b"vidsMJPG", &words(&[0, 0, 0, 1, 20, 0, frames, 0, 0, 0, 0, 0])));
    chunk(&mut strl, b"strf", &words(&[40]));
    chunk(&mut hdrl, b"LIST", &list(b"strl", &strl));
    strl.clear();
    chunk(&mut strl, b"strh", &list(b"auds\0\0\0\0", &words(&[0, 0, 0, 1, 16_000, 0, samples as u32, 0, 0, 0, 0, 0])));
    chunk(&mut strl, b"strf", &words(&[1 | 1 << 16, 16_000, 32_000, 2 | 16 << 16]));
    chunk(&mut hdrl, b"LIST", &list(b"strl", &strl));
    let mut movi = b"movi".to_vec();
    let sound: Vec<u8> = (0..samples).flat_map(|i| ((i % 1000) as i16 + 1).to_le_bytes()).collect();
    for part in sound.chunks(1600) {
        chunk(&mut movi, b"00dc", &[]);
        chunk(&mut movi, b"01wb", part);
    }
    let mut body = b"AVI ".to_vec();
    chunk(&mut body, b"LIST", &hdrl);
    chunk(&mut body, b"LIST", &movi);
    let mut file = Vec::new();
    chunk(&mut file, b"RIFF", &body);
    file
}
