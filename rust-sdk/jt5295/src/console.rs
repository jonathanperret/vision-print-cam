//! The program's log: a ring of 4 KB that the USB debug link reads (`apxd.py logs`), copied to the UART. The UART's output is on no pin
//! (PA7, where the BootROM puts it, is the status LED and the paper sensor), so it is for the emulator, which prints it.
use crate::{clock, global::Global, service, spr, time};
use core::fmt;

const RING: usize = 4096;
const QUEUE: usize = 2048;
struct Log {
    ring: [u8; RING],
    head: u32,
    tail: u32,
    dropped: u32,
}
struct Uart {
    queue: [u8; QUEUE],
    head: u32,
    tail: u32,
    /// The byte under way must be gone by then.
    sending: Option<time::Deadline>,
    on: bool,
    /// The registers as they were: 0x9080, 0x9084.
    saved: [u32; 2],
}
static LOG: Global<Log> = Global::new(Log { ring: [0; RING], head: 0, tail: 0, dropped: 0 });
static UART: Global<Uart> = Global::new(Uart { queue: [0; QUEUE], head: 0, tail: 0, sending: None, on: false, saved: [0; 2] });

/// The UART at 115200 bauds: control 0x9080, divider 0x9084 (reads as 0 whatever it holds), data 0x9088, status 0x908c; pin route 0x8340.
pub fn init() {
    UART.with(|u| {
        if u.on {
            return;
        }
        u.saved = [spr::read(0x9080), spr::read(0x9084)];
        spr::clear(0x8340, 31 << 5);
        spr::write(0x9080, 0);
        spr::write(0x9084, (clock::CPU_HZ + 57_600) / 115_200 - 1);
        spr::write(0x908c, 0x30);
        spr::write(0x9080, 0x10);
        (u.head, u.tail, u.sending, u.on) = (0, 0, None, true);
        // what was printed before, by the start of the program
        LOG.with(|l| {
            let count = l.head.wrapping_sub(l.tail).min(QUEUE as u32);
            for i in 0..count {
                u.queue[i as usize] = l.ring[l.head.wrapping_sub(count - i) as usize % RING];
            }
            u.head = count;
        });
    });
    service::on_poll(poll);
    service::on_stop_last(stop);
}
fn stop() {
    UART.with(|u| {
        if u.on {
            spr::write(0x9080, 0);
            spr::write(0x908c, 0x30);
            // The BootROM's own divider, for 144 MHz (stock 0x02033a68).
            spr::write(0x9084, if u.saved[1] != 0 { u.saved[1] } else { 1249 });
            spr::write(0x9080, u.saved[0]);
            u.on = false;
        }
    })
}
fn poll() {
    UART.with(|u| {
        if !u.on {
            return;
        }
        if let Some(end) = u.sending {
            if spr::read(0x908c) & 2 != 0 {
                spr::write(0x908c, 1);
            } else if end.passed() {
                u.tail = u.head;
            } else {
                return;
            }
            u.sending = None;
        }
        if u.tail != u.head {
            spr::write(0x9088, u.queue[u.tail as usize % QUEUE] as u32);
            u.tail = u.tail.wrapping_add(1);
            u.sending = Some(time::Deadline::after_ms(10));
        }
    })
}
fn uart_put(byte: u8) {
    let full = || UART.with(|u| u.on && u.head.wrapping_sub(u.tail) as usize == QUEUE);
    if full() {
        time::wait_while(656, || {
            poll();
            full()
        });
    }
    UART.with(|u| {
        if u.on && (u.head.wrapping_sub(u.tail) as usize) < QUEUE {
            u.queue[u.head as usize % QUEUE] = byte;
            u.head = u.head.wrapping_add(1);
        }
    })
}
/// Waits until the UART has sent everything, 300 ms at the most.
pub fn flush() {
    time::wait_while(time::ms(300), || {
        service::poll();
        UART.with(|u| u.on && (u.head != u.tail || u.sending.is_some()))
    });
}

pub fn write(bytes: &[u8]) {
    for &byte in bytes {
        LOG.with(|l| {
            if l.head.wrapping_sub(l.tail) as usize == RING {
                l.tail = l.tail.wrapping_add(1);
                l.dropped += 1;
            }
            l.ring[l.head as usize % RING] = byte;
            l.head = l.head.wrapping_add(1);
        });
        if byte == b'\n' {
            uart_put(b'\r');
        }
        uart_put(byte);
    }
}
/// Takes the oldest bytes of the log out.
pub fn read(to: &mut [u8]) -> usize {
    LOG.with(|l| {
        let count = to.len().min(l.head.wrapping_sub(l.tail) as usize);
        for byte in &mut to[..count] {
            *byte = l.ring[l.tail as usize % RING];
            l.tail = l.tail.wrapping_add(1);
        }
        count
    })
}
/// Bytes that nobody read in time.
pub fn dropped() -> u32 {
    LOG.with(|l| l.dropped)
}

pub struct Console;
impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write(s.as_bytes());
        Ok(())
    }
}
/// Prints a line in the log.
#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use ::core::fmt::Write as _;
        let _ = writeln!($crate::console::Console, $($arg)*);
    }};
}
