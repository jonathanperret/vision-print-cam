//! JPEG: camera frames to baseline JPEG, and JPEG files (also from other cameras) to the screen and to the printer's page.
//! Feature `jpeg`. Encoding ran on the camera (the
//! webcam, 640 x 480); decoding has run in the emulator only.
//!
//! ```ignore
//! let mut jpeg = Jpeg::take().unwrap();
//! let photo = camera.take_photo()?;                               // 640 x 480
//! let data = jpeg.encode_photo(photo.luma(), photo.chroma(), 640, 480, 90, Some(&date))?;
//! file.write(data)?;
//!
//! let mut picture = Picture::take().unwrap();                     // 320 x 240, NV21; a Gray8 drawing target
//! let mut file = card.open("/PHOTO/X.JPG")?;
//! jpeg.decode(&mut file, &mut picture, Rect::SCREEN)?;           // fitted and centred, black around, turned as Exif says
//! board.display.present_picture(&picture);
//! jpeg.decode_page(&mut file, &mut page)?;                        // feature `printer`: page is then 512 lines
//! ```
//! `decode` takes any [`Source`]: a `card::File` (feature `card`) or a `&[u8]`. Thumbnails are `decode` into a small [`Rect`].
//!
//! **What decodes.** Baseline (and extended 8-bit) JPEG, grey or YCbCr, any usual subsampling, any size up to 16384 x 16384.
//! Files of up to 256 KB, up to 2048 x 1536, 4:2:0 or 4:2:2 go through the hardware decoder (this camera's firmware's
//! peripheral at 0xc000): milliseconds. All others are decoded in software while being read, at 1/1, 1/2, 1/4 or 1/8 of their size:
//! a large photo takes seconds, mostly reading the card. A file with the stock firmware's preview at its end (`JRX` trailer), or
//! an Exif thumbnail for a small target, is shown from that. Progressive and arithmetic JPEG: [`JpegError::Progressive`],
//! [`JpegError::Unsupported`].
//!
//! **Encoding** is the hardware encoder's, 4:2:0, from NV21 planes: 640 x 480 in a few ms. Quality 1..100 (libjpeg's scale).
//!
//! **Memory:** 690 KB of buffers, 115 KB of it the [`Picture`]; while decoding in software, 7 KB of the heap and
//! 4 KB of the stack.
//!
//! **Times** in the emulator, card reading included: a camera photo to the screen about 50 ms and to the page 130 ms; 320 x 240
//! 4:4:4 in software 0.6 s; 4000 x 3000 (12 MP, software) 4 s. The C SDK measured 15 ms to decode and 5 to 8 ms to encode
//! 640 x 480 with the hardware, on the sister board.
//! **With the rest:** may run while the image sensors capture, while the microphone records and while the card is used (from the
//! same thread of control: every call returns when done). Not from inside a print job. One engine: one [`Jpeg`].
//! The slice [`Jpeg::encode`] returns lives in the decoder's input buffer: write it out before the next `jpeg` call.
use alloc::boxed::Box;
use core::{
    alloc::Layout,
    sync::atomic::{AtomicBool, Ordering},
};
use embedded_graphics::{Pixel, draw_target::DrawTarget, geometry::{OriginDimensions, Size}, pixelcolor::{Gray8, GrayColor}};

mod blit;
mod hw;
mod parse;
mod sw;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JpegError {
    /// Not a JPEG file.
    NotJpeg,
    /// The file ends early or contradicts itself.
    Damaged,
    /// A progressive JPEG.
    Progressive,
    /// A kind of JPEG this camera cannot read (arithmetic coding, 12 bits, CMYK, several scans).
    Unsupported,
    /// Larger than 16384 either way, or a picture to encode that does not fit.
    TooBig,
    /// The engine reported an error or did not finish.
    Hardware,
    /// Reading the source failed.
    Read,
}

impl JpegError {
    /// A few words for the screen.
    pub fn text(self) -> &'static str {
        match self {
            JpegError::NotJpeg => "not a JPEG file",
            JpegError::Damaged => "damaged file",
            JpegError::Progressive => "progressive JPEG",
            JpegError::Unsupported => "unsupported JPEG",
            JpegError::TooBig => "picture too large",
            JpegError::Hardware => "decoder error",
            JpegError::Read => "read error",
        }
    }
}

/// Where a JPEG comes from: a `card::File` or bytes in memory.
pub trait Source {
    fn size(&self) -> u64;
    /// Reads from `pos` into `out`; returns how much was there (less than `out` only at the end).
    fn read_at(&mut self, pos: u64, out: &mut [u8]) -> Result<usize, JpegError>;
}

impl Source for &[u8] {
    fn size(&self) -> u64 {
        self.len() as u64
    }
    fn read_at(&mut self, pos: u64, out: &mut [u8]) -> Result<usize, JpegError> {
        let from = (pos.min(self.len() as u64)) as usize;
        let n = out.len().min(self.len() - from);
        out[..n].copy_from_slice(&self[from..from + n]);
        Ok(n)
    }
}

#[cfg(feature = "card")]
impl Source for crate::card::File<'_> {
    fn size(&self) -> u64 {
        self.len()
    }
    fn read_at(&mut self, pos: u64, out: &mut [u8]) -> Result<usize, JpegError> {
        if pos >= self.len() {
            return Ok(0);
        }
        if self.position() != pos {
            self.seek(pos).map_err(|_| JpegError::Read)?;
        }
        self.read(out).map_err(|_| JpegError::Read)
    }
}

/// What a file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// As stored.
    pub width: u32,
    pub height: u32,
    /// Exif orientation: 1 upright, 3 upside down, 6 a quarter turn clockwise to be shown, 8 anticlockwise.
    pub orientation: u8,
    /// Whether the hardware decoded it (or would).
    pub hardware: bool,
}

/// A date and time for Exif.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Part of a [`Picture`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    pub const SCREEN: Rect = Rect { x: 0, y: 0, w: WIDTH, h: HEIGHT };
    pub const fn new(x: usize, y: usize, w: usize, h: usize) -> Rect {
        Rect { x, y, w, h }
    }
}

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;

#[repr(C, align(32))]
struct Planes {
    luma: [u8; WIDTH * HEIGHT],
    chroma: [u8; WIDTH * HEIGHT / 2],
}
static PICTURE_TAKEN: AtomicBool = AtomicBool::new(false);

/// A 320 x 240 NV21 picture: what the screen can show ([`crate::Display::present_picture`]). Also a drawing target in greys, to
/// write on it.
pub struct Picture(Box<Planes>);

impl Picture {
    /// The one picture, black, on the heap (115 KB); `None` while another exists or if the heap has no room.
    pub fn take() -> Option<Picture> {
        if PICTURE_TAKEN.load(Ordering::Relaxed) {
            return None;
        }
        // SAFETY: the layout has a size; zeros are a Planes, which the Box then owns. (Box::new would build it on the stack.)
        let planes = unsafe { alloc::alloc::alloc_zeroed(Layout::new::<Planes>()) }.cast::<Planes>();
        if planes.is_null() {
            return None;
        }
        PICTURE_TAKEN.store(true, Ordering::Relaxed);
        let mut p = Picture(unsafe { Box::from_raw(planes) });
        p.clear_black();
        Some(p)
    }
    fn planes(&self) -> &Planes {
        &self.0
    }
    fn planes_mut(&mut self) -> &mut Planes {
        &mut self.0
    }
    pub fn luma(&self) -> &[u8; WIDTH * HEIGHT] {
        &self.planes().luma
    }
    pub fn chroma(&self) -> &[u8; WIDTH * HEIGHT / 2] {
        &self.planes().chroma
    }
    pub fn planes_mut_both(&mut self) -> (&mut [u8; WIDTH * HEIGHT], &mut [u8; WIDTH * HEIGHT / 2]) {
        let p = self.planes_mut();
        (&mut p.luma, &mut p.chroma)
    }
    pub fn clear_black(&mut self) {
        self.fill(Rect::SCREEN, 0);
    }
    /// A grey rectangle.
    pub fn fill(&mut self, r: Rect, grey: u8) {
        let p = self.planes_mut();
        let (x1, y1) = ((r.x + r.w).min(WIDTH), (r.y + r.h).min(HEIGHT));
        for y in r.y..y1 {
            p.luma[y * WIDTH + r.x.min(x1)..y * WIDTH + x1].fill(grey);
        }
        for y in r.y / 2..y1 / 2 {
            p.chroma[y * WIDTH + (r.x & !1).min(x1)..y * WIDTH + x1].fill(128);
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        PICTURE_TAKEN.store(false, Ordering::Relaxed);
    }
}

impl OriginDimensions for Picture {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for Picture {
    type Color = Gray8;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        let p = self.planes_mut();
        for Pixel(at, c) in pixels {
            if (at.x as u32) < WIDTH as u32 && (at.y as u32) < HEIGHT as u32 {
                let (x, y) = (at.x as usize, at.y as usize);
                p.luma[y * WIDTH + x] = c.luma();
                p.chroma[y / 2 * WIDTH + (x & !1)..][..2].fill(128);
            }
        }
        Ok(())
    }
}

/// The input buffer: a file for the hardware decoder, and the encoder's output.
pub(crate) const IN_BYTES: usize = 256 * 1024;
/// Where the decoders put their pictures before they are scaled into place.
pub(crate) const WORK_BYTES: usize = 320 * 1024;

#[repr(C, align(32))]
struct Buffers {
    input: [u8; IN_BYTES],
    work: [u8; WORK_BYTES],
}
static mut BUFFERS: Buffers = Buffers { input: [0; IN_BYTES], work: [0; WORK_BYTES] };
static TAKEN: AtomicBool = AtomicBool::new(false);

/// [`Jpeg::encode`] into the caller's room, without the codec's buffers: for [`crate::webcam`]'s encoder. `out` starts on a 32-byte
/// boundary and is at least 4 KB; returns the file's length.
pub fn encode_into(luma: &[u8], chroma: &[u8], width: usize, height: usize, quality: u8, out: &mut [u8]) -> Result<usize, JpegError> {
    hw::encode(luma, chroma, (width, height), (width, height), quality, out)
}

/// [`encode_into`] for a file larger than the picture (`from` and `to`: width, height), which the hardware enlarges. Not known to make one smaller.
pub fn encode_scaled_into(luma: &[u8], chroma: &[u8], from: (usize, usize), to: (usize, usize), quality: u8, out: &mut [u8]) -> Result<usize, JpegError> {
    hw::encode(luma, chroma, from, to, quality, out)
}

/// The codec.
pub struct Jpeg {
    pub(crate) input: &'static mut [u8; IN_BYTES],
    pub(crate) work: &'static mut [u8; WORK_BYTES],
}

/// Room left before the encoder's output for Exif.
pub(crate) const HEAD_ROOM: usize = 512;

impl Jpeg {
    /// The one `Jpeg`; `None` while another exists. Touches no register.
    pub fn take() -> Option<Jpeg> {
        if TAKEN.load(Ordering::Relaxed) {
            return None;
        }
        TAKEN.store(true, Ordering::Relaxed);
        // SAFETY: TAKEN makes this the only reference.
        let b = unsafe { &mut *&raw mut BUFFERS };
        Some(Jpeg { input: &mut b.input, work: &mut b.work })
    }

    /// The buffer the hardware takes a file from, for a caller that reads the file itself ([`Self::decode_loaded`]).
    #[cfg(feature = "avi")]
    pub(crate) fn input(&mut self) -> &mut [u8] {
        &mut self.input[..]
    }

    /// NV21 planes (`width` x `height`, both even, multiples of 16 are safest, luma pitch `width` rounded up to 32) to a JFIF file.
    /// The planes must start on a 32-byte boundary, as the camera's do.
    pub fn encode(&mut self, luma: &[u8], chroma: &[u8], width: usize, height: usize, quality: u8) -> Result<&[u8], JpegError> {
        let n = hw::encode(luma, chroma, (width, height), (width, height), quality, &mut self.input[HEAD_ROOM..])?;
        Ok(&self.input[HEAD_ROOM..HEAD_ROOM + n])
    }

    /// [`encode`](Self::encode) with an Exif header: the size, the camera, and the date if given.
    pub fn encode_photo(&mut self, luma: &[u8], chroma: &[u8], width: usize, height: usize, quality: u8, date: Option<&DateTime>) -> Result<&[u8], JpegError> {
        let n = hw::encode(luma, chroma, (width, height), (width, height), quality, &mut self.input[HEAD_ROOM..])?;
        let mut app1 = [0u8; HEAD_ROOM - 8];
        let a = parse::exif_segment(&mut app1, width as u32, height as u32, date);
        // SOI, APP1, then what the encoder wrote after its SOI.
        let start = HEAD_ROOM - a;
        self.input[start..start + 2].copy_from_slice(&[0xff, 0xd8]);
        self.input[start + 2..start + 2 + a].copy_from_slice(&app1[..a]);
        Ok(&self.input[start..HEAD_ROOM + n])
    }

    /// Encodes to where [`Self::input`] has `HEAD_ROOM` bytes before it: the video recorder writes chunk headers there.
    #[cfg(feature = "avi")]
    pub(crate) fn encode_at_head(&mut self, luma: &[u8], chroma: &[u8], width: usize, height: usize, quality: u8) -> Result<usize, JpegError> {
        hw::encode(luma, chroma, (width, height), (width, height), quality, &mut self.input[HEAD_ROOM..])
    }

    /// [`encode_photo`](Self::encode_photo) for a caller that writes the file out in pieces: returns where it is, for
    /// [`encoded`](Self::encoded). Good until the next call that encodes or decodes.
    pub fn encode_photo_to(&mut self, luma: &[u8], chroma: &[u8], width: usize, height: usize, quality: u8, date: Option<&DateTime>) -> Result<core::ops::Range<usize>, JpegError> {
        let base = self.input.as_ptr() as usize;
        let data = self.encode_photo(luma, chroma, width, height, quality, date)?;
        let from = data.as_ptr() as usize - base;
        Ok(from..from + data.len())
    }
    pub fn encoded(&self, at: core::ops::Range<usize>) -> &[u8] {
        &self.input[at]
    }

    /// The size of the picture in a file.
    pub fn info(&mut self, source: &mut dyn Source) -> Result<Info, JpegError> {
        let len = source.size();
        let h = parse::header(source, 0, len)?;
        Ok(h.info())
    }

    /// Decodes into `rect` of `picture`: as large as fits with its shape, centred, black around it, turned as Exif says.
    pub fn decode(&mut self, source: &mut dyn Source, picture: &mut Picture, rect: Rect) -> Result<Info, JpegError> {
        let rect = Rect { x: rect.x & !1, y: rect.y & !1, w: rect.w.min(WIDTH - rect.x) & !1, h: rect.h.min(HEIGHT - rect.y) & !1 };
        let p = picture.planes_mut();
        let dest = blit::Dest { luma: &mut p.luma, chroma: Some(&mut p.chroma), pitch: WIDTH, rect };
        self.decode_to(source, dest, false, 0).map(|(info, _)| info)
    }

    /// Decodes onto the printer's page as a photo: 512 lines, the picture's long side along the paper, white around it, with the
    /// stock contrast stretch. A landscape 4:3 photo fills it, as the stock firmware prints one.
    #[cfg(feature = "printer")]
    pub fn decode_page(&mut self, source: &mut dyn Source, page: &mut crate::printer::Page) -> Result<Info, JpegError> {
        let luma = page.photo_buffer();
        luma.fill(255);
        let rect = Rect { x: 0, y: 0, w: crate::printer::PHOTO_LINES, h: crate::printer::DOTS };
        let dest = blit::Dest { luma, chroma: None, pitch: crate::printer::PHOTO_LINES, rect };
        let (info, done) = self.decode_to(source, dest, true, 255)?;
        page.stretch_photo(done);
        Ok(info)
    }

    /// Returns what the file holds and the part of `dest` the picture went to. `landscape` turns a portrait picture.
    fn decode_to(&mut self, source: &mut dyn Source, mut dest: blit::Dest<'_>, landscape: bool, around: u8) -> Result<(Info, Rect), JpegError> {
        let size = source.size();
        let mut h = parse::header(source, 0, size)?;
        let info = h.info();
        let orientation = info.orientation;
        // The stock firmware's preview at the end of its large photos, as its Play Back and print do; else an Exif thumbnail
        // when that is large enough for the target.
        let small = dest.rect.w <= h.thumbnail_width as usize && dest.rect.h <= 160;
        let other = parse::stock_preview(source).or(if small { h.thumbnail } else { None });
        let (mut base, mut len) = (0, size);
        if let Some((pos, n)) = other
            && let Ok(inner) = parse::header(source, pos, n)
        {
            h = inner;
            (base, len) = (pos, n);
        }
        let turns = match orientation {
            3 => 2,
            6 => 1,
            8 => 3,
            _ => 0,
        };
        let turns = if landscape && ((h.width < h.height) != (turns & 1 == 1)) && h.width != h.height { (turns + 1) & 3 } else { turns };
        let plan = blit::Plan::new(h.width as usize, h.height as usize, turns, dest.rect);
        dest.surround(plan.rect, around);
        if h.hardware(len) {
            let n = len as usize;
            if source.read_at(base, &mut self.input[..n])? != n {
                return Err(JpegError::Read);
            }
            match hw::decode(&h, self.input, n, self.work, plan.decoded(&h)) {
                Ok(image) => {
                    plan.draw(&mut dest, &image.strip(), image.size());
                    return Ok((Info { hardware: true, ..info }, plan.rect));
                }
                // The hardware is particular; the software decoder reads the file again.
                Err(e) => crate::println!("apx: jpeg: hardware decoder {e:?}, trying software"),
            }
        }
        sw::decode(&h, source, base, len, self.input, self.work, &plan, &mut dest)?;
        Ok((Info { hardware: false, ..info }, plan.rect))
    }

    /// Decodes a file already in [`Self::input`] to NV21 of exactly `width` x `height` (no larger than the picture, hardware only):
    /// the video player's path.
    #[cfg(feature = "avi")]
    pub(crate) fn decode_loaded(&mut self, len: usize, picture: &mut Picture, rect: Rect) -> Result<(), JpegError> {
        let mut source: &[u8] = &self.input[..len];
        let h = parse::header(&mut source, 0, len as u64)?;
        let p = picture.planes_mut();
        let mut dest = blit::Dest { luma: &mut p.luma, chroma: Some(&mut p.chroma), pitch: WIDTH, rect };
        let plan = blit::Plan::new(h.width as usize, h.height as usize, 0, rect);
        if !h.hardware(len as u64) {
            return Err(JpegError::Unsupported);
        }
        let image = hw::decode(&h, self.input, len, self.work, plan.decoded(&h))?;
        plan.draw(&mut dest, &image.strip(), image.size());
        Ok(())
    }
}

impl Drop for Jpeg {
    fn drop(&mut self) {
        TAKEN.store(false, Ordering::Relaxed);
    }
}
