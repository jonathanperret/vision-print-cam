//! Hand-written declarations of the few C SDK functions this example calls
//! (appotech/soc.h, uart.h, display.h, debug.h, buttons.h, usb.h). Only scalars and pointers cross the boundary.
#![allow(dead_code)]
use core::ffi::{c_int, c_uint, c_void};

pub const DISPLAY_READY: c_uint = 2;
pub const DISPLAY_BUSY: c_uint = 3;
pub const DISPLAY_ERROR: c_uint = 4;

#[repr(C)]
#[derive(Default)]
pub struct UartInfo {
    pub initialized: u32, pub baud: u32, pub divider: u32, pub tx_route: u32, pub rx_route: u32,
    pub tx_bytes: u32, pub rx_bytes: u32, pub tx_queued: u32, pub rx_queued: u32, pub rx_dropped: u32,
    pub timeouts: u32, pub control: u32, pub status: u32, pub console_enabled: u32, pub console_dropped: u32,
}

pub const APX_UART_NO_PIN: c_uint = 0;

pub const BUTTON_SHUTTER: u32 = 1;
pub const BUTTON_POWER: u32 = 32;

#[repr(C)]
#[derive(Default)]
pub struct ButtonsInfo {
    pub state: u32, pub raw_state: u32, pub adc_timeouts: u32, pub events_dropped: u32,
    pub adc: u16, pub power: u8, pub led: u8,
}

unsafe extern "C" {
    pub fn apx_buttons_get_info(info: *mut ButtonsInfo);
    pub fn apx_maintenance();
    pub fn apx_power_off() -> u32;
    pub fn apx_ticks() -> u32;
    pub fn apx_uart_init(baud: c_uint, tx_route: c_uint, rx_route: c_int) -> c_int;
    pub fn apx_uart_poll();
    pub fn apx_uart_console_enable(enabled: c_int) -> c_int;
    pub fn apx_uart_console_put(value: core::ffi::c_char);
    pub fn apx_uart_get_info(info: *mut UartInfo);
    pub fn apx_usb_init();
    pub fn apx_debug_poll();
    pub fn apx_buttons_init();
    pub fn apx_buttons_poll();
    pub fn apx_display_init();
    pub fn apx_display_poll();
    pub fn apx_display_status() -> c_uint;
    pub fn apx_display_width() -> c_uint;
    pub fn apx_display_height() -> c_uint;
    pub fn apx_display_fill(x: c_uint, y: c_uint, w: c_uint, h: c_uint, color: u16) -> c_int;
    pub fn apx_display_blit_nv21(x: c_uint, y: c_uint, w: c_uint, h: c_uint, luma: *const u8, chroma: *const u8, pitch: c_uint) -> c_int;
    pub fn malloc(size: usize) -> *mut c_void;
    pub fn free(p: *mut c_void);
}
