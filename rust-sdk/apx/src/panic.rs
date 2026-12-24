//! The panic handler: the message on the console (USB log and UART) and on the screen, then the USB debug link stays served so the
//! host can still read memory or send the camera back to the loader. A power cycle restarts the stock firmware.
use core::fmt::Write;
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, Ordering};

static PANICKING: AtomicBool = AtomicBool::new(false);

struct Buf {
    data: [u8; 480],
    len: usize,
}

impl Write for Buf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.data.len() - self.len);
        self.data[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // First of all: the print head's strobe low (it heats when high).
    #[cfg(feature = "printer")]
    crate::printhead::strobe_low();
    if !PANICKING.load(Ordering::Relaxed) {
        PANICKING.store(true, Ordering::Relaxed);
        crate::println!("RUST PANIC: {info}");
        crate::console::flush();

        let mut where_ = Buf { data: [0; 480], len: 0 };
        if let Some(l) = info.location() {
            let _ = write!(where_, "at {}:{}:{}", l.file(), l.line(), l.column());
        }
        let mut msg = Buf { data: [0; 480], len: 0 };
        let _ = write!(msg, "{}", info.message());
        // Wrap at 43 columns of the 7 x 13 font.
        let mut lines: [&str; 12] = [""; 12];
        let mut n = 0;
        for text in [core::str::from_utf8(&where_.data[..where_.len]).unwrap_or("?"), "", core::str::from_utf8(&msg.data[..msg.len]).unwrap_or("?")] {
            let mut rest = text;
            if rest.is_empty() && n < lines.len() {
                n += 1;
            }
            while !rest.is_empty() && n < lines.len() {
                let mut cut = rest.len().min(43);
                while !rest.is_char_boundary(cut) {
                    cut -= 1;
                }
                lines[n] = &rest[..cut];
                rest = &rest[cut..];
                n += 1;
            }
        }
        crate::display::show_panic("RUST PANIC", &lines[..n]);
    }
    #[cfg(feature = "livedisk")]
    crate::livedisk::abandon();
    loop {
        #[cfg(feature = "livedisk")]
        crate::usblink::poll();
        unsafe {
            crate::sys::apx_debug_poll();
            crate::sys::apx_display_poll();
            crate::sys::apx_maintenance();
        }
    }
}
