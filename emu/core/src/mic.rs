//! The microphone's DMA at 0x9100..0x9120, for RAM launches and the stock firmware alike.
//!
//! From the drivers: the stock firmware's (re/stock-211646.dis 0x0202c300..0x0202c660) and the SDK's `microphone.c`: 9108
//! destination, 910c words - 1, 9100 bit 3 takes them (at once when idle, else as the next buffer), bit 0 captures, 9114 bit 0
//! "buffer full", bit 1 "half full", bit 2 "ready" after bit 31, cleared by writing ones to bits 8..11.
//! INVENTED: what is heard (a triangle wave of 500 Hz, amplitude 8000, continuous in emulated time), the sample rate of each
//! value of 9100 bits 16..27 (the SDK's and the stock firmware's two sets), that a full buffer with none programmed after it
//! stops the DMA, and that no interrupt is raised.
use crate::{elog, Emu, Host};

#[derive(Default)]
pub(crate) struct Mic {
    /// Destination and samples of the buffer being filled, and of the one after it.
    current: Option<(u32, u32)>,
    next: Option<(u32, u32)>,
    position: u32,
    time_ps: u64,
    /// Samples since the start of emulated time, for the wave.
    heard: u64,
}

fn rate(control: u32) -> u32 {
    match (control >> 16) & 0xfff {
        0x05f | 0x077 => 8000,
        0x00b | 0x015 => 32000,
        _ => 16000,
    }
}

impl<H: Host> Emu<H> {
    fn mic_enabled(&self) -> bool {
        self.sprv[0x9100] & 1 != 0
    }
    pub(crate) fn mic_run(&mut self) {
        let now = self.now_ps();
        if !self.mic_enabled() {
            self.mic.time_ps = now;
            return;
        }
        let rate = rate(self.sprv[0x9100]);
        let step = 1_000_000_000_000u64 / rate as u64;
        while now - self.mic.time_ps >= step {
            self.mic.time_ps += step;
            self.mic.heard += 1;
            let Some((address, samples)) = self.mic.current else { continue };
            let period = rate as u64 / 500;
            let phase = (self.mic.heard % period) as i64 * 32000 / period as i64;
            let sample = (if phase < 16000 { phase - 8000 } else { 24000 - phase }) as i16;
            if let Some(out) = self.mem_mut(address.wrapping_add(2 * self.mic.position), 2) {
                out.copy_from_slice(&sample.to_le_bytes());
            }
            self.mic.position += 1;
            if self.mic.position == samples / 2 {
                self.sprv[0x9114] |= 2;
            }
            if self.mic.position >= samples {
                self.sprv[0x9114] |= 1;
                self.mic.position = 0;
                self.mic.current = self.mic.next.take();
            }
        }
    }
    pub(crate) fn mic_write(&mut self, s: u32, v: u32) {
        self.mic_run();
        match s {
            0x9100 => {
                let rose = v & !self.sprv[0x9100];
                self.sprv[0x9100] = v;
                if rose & 8 != 0 {
                    let buffer = (self.sprv[0x9108], (self.sprv[0x910c].wrapping_add(1) & 0x7fff) * 2);
                    if self.mic.current.is_some() && self.mic_enabled() {
                        self.mic.next = Some(buffer);
                    } else {
                        self.mic.current = Some(buffer);
                        self.mic.position = 0;
                    }
                }
                if rose & 1 != 0 {
                    self.mic.position = 0;
                    if self.log_once(41, v) {
                        elog!(self, "microphone: capture at {} Hz", rate(v));
                    }
                }
                if v & 1 == 0 {
                    self.mic.next = None;
                }
            }
            _ => {
                // 9114: bits 0..3 are events, 8..11 clear them
                let mut status = self.sprv[0x9114] & 0xf & !((v >> 8) & 0xf);
                if v & 0x8000_0000 != 0 {
                    status |= 4;
                }
                self.sprv[0x9114] = v & !0xf0f | status;
            }
        }
    }
}
