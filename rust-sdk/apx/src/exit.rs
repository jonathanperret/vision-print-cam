//! The end of a program that the card launcher started: back to the launcher. Its kernel is still in RAM (../../launcher/README.md); it loads
//! the rest again from the card.
//!
//! Only `core` and the C SDK are needed here: ../../example uses this file without the rest of the library.
#[path = "../../launcher/kernel/src/record.rs"]
mod record;
use record::Record;

unsafe extern "C" {
    fn apx_buttons_poll();
    fn apx_buttons_get_info(info: *mut [u32; 8]);
    fn apx_display_backlight(on: i32) -> i32;
    fn apx_storage_prepare_bootrom() -> u32;
    fn apx_usb_poll();
    fn apx_usb_tx_idle() -> i32;
    fn apx_ticks() -> u32;
    fn apx_delay_ms(ms: u32);
    fn apx_exception_restore();
    fn apx_printer_shutdown();
    fn apx_camera_shutdown();
    fn apx_mic_shutdown();
    fn apx_audio_shutdown();
    fn apx_jpeg_shutdown();
    fn apx_uart_shutdown();
    fn apx_spi_shutdown();
    fn apx_battery_shutdown();
    fn apx_buttons_shutdown();
    fn apx_display_shutdown();
    fn apx_sd_shutdown();
}
const POWER: u32 = 32;
const SECOND: u32 = 32768;

/// Serves the USB link and the watchdog while `busy`, `most` ticks at the most.
unsafe fn wait(most: u32, busy: impl Fn() -> bool) {
    unsafe {
        let start = apx_ticks();
        while busy() && apx_ticks().wrapping_sub(start) < most {
            apx_usb_poll();
        }
    }
}

/// Stops what a program may have had running, in the order of `apx_power_off`, but for the card, the keys, the screen and the UART.
pub fn put_away() {
    unsafe {
        apx_printer_shutdown();
        apx_camera_shutdown();
        apx_mic_shutdown();
        apx_audio_shutdown();
        apx_jpeg_shutdown();
        apx_spi_shutdown();
        apx_battery_shutdown();
    }
}

/// Stops the card's controller. The card must not be mounted; mounting it starts the controller again.
#[allow(dead_code)]
pub fn card_off() {
    unsafe { apx_sd_shutdown() }
}

/// Whether [`to_launcher`] can work: the launcher started this program, and its kernel is undamaged.
pub fn possible() -> bool {
    Record::find().is_some()
}

/// Puts the hardware away in the order of `apx_power_off`, which leaves the clock and the USB pull-up to the kernel, and goes. If the kernel
/// then cannot load the launcher, it turns the camera off. Returns only if nothing was done: see [`possible`].
pub fn to_launcher() {
    let Some(record) = Record::find() else { return };
    unsafe {
        // Dark at once, so that whoever holds POWER lets go: held for longer, the key would reach the launcher.
        apx_display_backlight(0);
        wait(10 * SECOND, || {
            let mut info = [0; 8];
            apx_buttons_poll();
            apx_buttons_get_info(&mut info);
            info[0] & POWER != 0
        });
        if apx_storage_prepare_bootrom() != 0 {
            return; // a file could not be closed: apx_power_off says so
        }
        wait(SECOND / 2, || apx_usb_tx_idle() == 0);
        apx_delay_ms(100); // the last lines of the log go to the computer
        put_away();
        apx_uart_shutdown();
        apx_buttons_shutdown();
        apx_display_shutdown();
        apx_sd_shutdown();
        apx_exception_restore();
        let back: extern "C" fn() -> ! = core::mem::transmute(record.back as usize);
        back()
    }
}
