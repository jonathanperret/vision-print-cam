//! The way in while the camera is a USB disk or a webcam: the debug link's questions (`tools/apxd.py`, `tools/ramlaunch.py`) as **vendor requests on
//! endpoint 0**, which every USB device has and which a computer can send to a disk it has mounted, without root and without taking
//! the disk away. The bulk debug link cannot be there: it and the disk both need endpoint 1, the only one with an OUT side.
//!
//! - `0x40, 0xa0`: an APXD request (24 bytes, as on the bulk link) for INFO, LOG, READ (RAM only), BOOTROM or SYSTEM
//!   (address 4 restarts, 5 powers off).
//! - `0xc0, 0xa0`: its answer.
//!
//! - For a test run from the computer ([`crate::remote`], `tools/camtest.py`): KEYS (32; address = keys, bit n = key n of `Key::ALL`;
//!   length = for how many ms, 0 lets go), SHOT (33; takes a picture of the screen: answers 0 ask again, 1 ready, 2 none, 3 no memory) and
//!   PIXELS (34; address = from which byte of its NV21).
//!
//! BOOTROM, restart and power off are done by [`poll`], after the answer has gone: the camera leaves the bus first, so that the computer
//! does not take the disk for the loader. A program that is in the middle of writing a file may [`hold`] them back for 5 s at most.
//! The vendor SCSI command `0xDA`, the stock firmware's, does the same as BOOTROM (for a computer that would refuse the requests).
//!
//! The program's Makefile must compile TinyUSB's `usbd.c` **without `-flto`**, or its empty default stays.
use crate::{println, sys};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

const REQUEST: u8 = 0xa0;
const KEYS: u8 = 32;
const SHOT: u8 = 33;
const PIXELS: u8 = 34;
const HEADER: usize = 24;
const PAYLOAD: usize = 4096;
const STAGE_SETUP: u8 = 1;
const STAGE_ACK: u8 = 3;

#[repr(C)]
pub struct SetupPacket {
    kind: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
}

#[repr(C, align(4))]
struct Buffers {
    asked: [u8; 64],
    answer: [u8; HEADER + PAYLOAD],
}
struct Shared(UnsafeCell<Buffers>);
// SAFETY: one core, no interrupts; only the USB callback touches it.
unsafe impl Sync for Shared {}
static BUFFERS: Shared = Shared(UnsafeCell::new(Buffers { asked: [0; 64], answer: [0; HEADER + PAYLOAD] }));
/// Bytes of the answer waiting to be fetched.
static ANSWER: AtomicU32 = AtomicU32::new(0);

/// What [`poll`] has to do.
const BOOTROM: u32 = 1;
const RESTART: u32 = 2;
const POWER_OFF: u32 = 3;
static ACTION: AtomicU32 = AtomicU32::new(0);
static ASKED_AT: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
static DOING: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn tud_control_xfer(rhport: u8, request: *const SetupPacket, buffer: *mut u8, length: u16) -> bool;
    fn tud_disconnect() -> bool;
    fn apx_log_read(buffer: *mut u8, capacity: usize) -> usize;
    fn apx_log_dropped() -> u32;
    fn apx_bootrom();
    fn apx_system_prepare(action: u32) -> u32;
    fn apx_system_commit(action: u32);
    fn apx_delay_ms(ms: u32);
    #[cfg(feature = "card")]
    fn apx_sd_sync() -> i32;
    fn apx_usb_mode() -> u32;
}

/// While true, a request to leave waits (5 s at most).
pub fn hold(on: bool) {
    HELD.store(on, Relaxed);
}

pub(crate) fn request_bootrom() {
    act(BOOTROM);
}
fn act(what: u32) {
    ASKED_AT.store(unsafe { sys::apx_ticks() }, Relaxed);
    ACTION.store(what, Relaxed);
}

/// Does what a request asked for. Call often (`apx::service` does); not from a USB callback.
pub fn poll() {
    let what = ACTION.load(Relaxed);
    if what == 0 || DOING.load(Relaxed) {
        return;
    }
    let waited = unsafe { sys::apx_ticks() }.wrapping_sub(ASKED_AT.load(Relaxed));
    if waited < 32768 / 10 || (HELD.load(Relaxed) && waited < 5 * 32768) {
        return;
    }
    DOING.store(true, Relaxed); // the waits below call back into the poll
    println!("apx: usb: leaving, {}", match what { BOOTROM => "to the loader", RESTART => "restart", _ => "power off" });
    crate::console::flush();
    unsafe {
        #[cfg(feature = "card")]
        apx_sd_sync();
        tud_disconnect();
        apx_delay_ms(400);
        match what {
            BOOTROM => apx_bootrom(),
            _ => {
                let action = if what == RESTART { 1 } else { 2 };
                if apx_system_prepare(action) == 0 {
                    apx_system_commit(action);
                }
            }
        }
    }
}

struct Text<'a> {
    into: &'a mut [u8],
    used: usize,
}
impl core::fmt::Write for Text<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.used + s.len();
        self.into.get_mut(self.used..end).ok_or(core::fmt::Error)?.copy_from_slice(s.as_bytes());
        self.used = end;
        Ok(())
    }
}

fn word(data: &[u8], at: usize) -> u32 {
    // bytes, because this CPU skips unaligned loads
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// What the camera is to the computer just now.
fn link() -> &'static str {
    // SAFETY: a number of the SDK's.
    match unsafe { apx_usb_mode() } {
        crate::usb::MODE_DEBUG => "usb debug",
        crate::usb::MODE_DISK => "usb disk",
        _ => "usb webcam",
    }
}

/// Makes the answer to the request in `asked`; returns its length.
fn answer(asked: &[u8], answer: &mut [u8; HEADER + PAYLOAD]) -> usize {
    let (header, body) = answer.split_at_mut(HEADER);
    header.copy_from_slice(&asked[..HEADER]);
    let (operation, space, width) = (asked[5], asked[6], asked[7] as u32);
    let (address, length) = (word(asked, 12), word(asked, 16) as usize);
    let mut status = 0u32;
    let mut output = 0;
    if asked[..4] != *b"APXD" || asked[4] != 1 || (length > PAYLOAD && operation != KEYS) {
        status = 1; // invalid
    } else if operation == KEYS {
        crate::remote::press(address as u8 & 0x7f, word(asked, 16));
    } else {
        match operation {
            SHOT => {
                body[0] = crate::remote::ask_picture() as u8;
                output = 1;
            }
            PIXELS => output = crate::remote::picture(address as usize, &mut body[..length]),
            0 => {
                let mut text = Text { into: body, used: 0 };
                let written = core::fmt::write(
                    &mut text,
                    format_args!(
                        "{{\"protocol\":1,\"board\":\"vision-211646\",\"build_id\":\"{}\",\"max_payload\":4096,\"link\":\"{}\",\"log_dropped\":{}}}",
                        crate::BUILD_ID,
                        link(),
                        unsafe { apx_log_dropped() }
                    ),
                );
                if written.is_ok() {
                    output = text.used;
                } else {
                    status = 1;
                }
            }
            1 => {
                let end = address.checked_add(length as u32);
                if space != 0 || !matches!(width, 1 | 2 | 4) || address % width != 0 || length as u32 % width != 0 {
                    status = 3; // range
                } else if address < 0x0200_0000 || end.is_none_or(|e| e > 0x0240_0000) {
                    status = 3;
                } else {
                    for (i, byte) in body[..length].iter_mut().enumerate() {
                        // SAFETY: inside the RAM.
                        *byte = unsafe { core::ptr::read_volatile((address as usize + i) as *const u8) };
                    }
                    output = length;
                }
            }
            3 => act(BOOTROM),
            4 => output = unsafe { apx_log_read(body.as_mut_ptr(), length) },
            7 if address == 4 => act(RESTART),
            7 if address == 5 => act(POWER_OFF),
            _ => status = 2, // unsupported
        }
    }
    header[16..20].copy_from_slice(&(output as u32).to_le_bytes());
    header[20..24].copy_from_slice(&status.to_le_bytes());
    HEADER + output
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tud_vendor_control_xfer_cb(rhport: u8, stage: u8, setup: *const SetupPacket) -> bool {
    // SAFETY: TinyUSB's packet, and our buffers, which nothing else touches.
    let (packet, buffers) = unsafe { (&*setup, &mut *BUFFERS.0.get()) };
    if packet.request != REQUEST || packet.value != 0 || packet.index != 0 {
        return false;
    }
    match (packet.kind, stage) {
        (0x40, STAGE_SETUP) => {
            ANSWER.store(0, Relaxed);
            let length = packet.length as usize;
            (HEADER..=buffers.asked.len()).contains(&length) && unsafe { tud_control_xfer(rhport, setup, buffers.asked.as_mut_ptr(), packet.length) }
        }
        (0x40, STAGE_ACK) => {
            ANSWER.store(answer(&buffers.asked, &mut buffers.answer) as u32, Relaxed);
            true
        }
        (0xc0, STAGE_SETUP) => {
            let length = ANSWER.load(Relaxed);
            if length == 0 {
                return false;
            }
            ANSWER.store(0, Relaxed);
            unsafe { tud_control_xfer(rhport, setup, buffers.answer.as_mut_ptr(), length.min(packet.length as u32) as u16) }
        }
        _ => true,
    }
}
