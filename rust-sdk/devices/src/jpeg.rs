//! The webcam page's encoder: the SoC's JPEG engine through the SDK's `jpeg.c`.
use apx::time::Instant;

const DONE: u32 = 3;
const ERROR: u32 = 4;
/// Quality 70 of the standard tables: smaller files than the stock's quantisers (about 90).
const QUALITY: u32 = 70;

#[repr(C)]
#[derive(Default)]
struct Info {
    state: u32,
    error: u32,
    status: u32,
    width: u32,
    height: u32,
    output_width: u32,
    output_height: u32,
    pitch: u32,
    bytes: u32,
    ticks: u32,
}

unsafe extern "C" {
    fn apx_jpeg_encode_start(luma: *const u8, chroma: *const u8, source_width: u32, source_height: u32, pitch: u32, width: u32, height: u32,
        selector: u32, jpeg: *mut u8, capacity: usize) -> i32;
    fn apx_jpeg_set_encode_quality(quality: u32);
    fn apx_jpeg_poll();
    fn apx_jpeg_get_info(info: *mut Info);
}

#[derive(Default)]
pub struct Encoder {
    failures: u32,
}

impl Encoder {
    pub fn encode(&mut self, luma: &[u8], chroma: &[u8], width: usize, height: usize, out: &mut [u8]) -> Option<usize> {
        let (w, h) = (width as u32, height as u32);
        let mut info = Info::default();
        // SAFETY: the planes and the output are as long as said; the engine is waited for before they are used again.
        let started = unsafe {
            apx_jpeg_set_encode_quality(QUALITY);
            apx_jpeg_encode_start(luma.as_ptr(), chroma.as_ptr(), w, h, w, w, h, 8, out.as_mut_ptr(), out.len())
        };
        let t = Instant::now();
        while started == 0 {
            unsafe {
                apx_jpeg_poll();
                apx_jpeg_get_info(&mut info);
            }
            if info.state == DONE || info.state == ERROR || t.ms_since() > 3000 {
                break;
            }
            apx::service();
        }
        if info.state == DONE {
            return Some(info.bytes as usize);
        }
        if self.failures == 0 {
            apx::println!("devices: jpeg: start {started}, state {}, error {}", info.state, info.error);
        }
        self.failures += 1;
        None
    }
}
