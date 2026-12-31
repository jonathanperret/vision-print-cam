# Whose work the Rust code builds on

**[matu6968/appotech-sdk](https://github.com/matu6968/appotech-sdk)**, a C SDK for two other cameras with this chip (MIT licence, [LICENSE-appotech-sdk](LICENSE-appotech-sdk)).
Our drivers began from it and from this camera's own firmware. Each file named here says so at its top.

| Ours | Theirs (in `src/`) | |
|---|---|---|
| `jt5295/src/clock.rs` | `clock.c`, `clock_pair.S` | ported |
| `jt5295/src/exception.rs` | `exception.c` | ported |
| `jt5295/src/intrinsics.rs` | `hwmuldiv.S` | multiply and divide ported |
| `jt5295/src/rt.rs` | `startup.S` | the entry code ported |
| `jt5295/src/end.rs`, `cache.rs` | `runtime.c` | the way back to the loader and the cache's range operations ported |
| `jt5295/src/audio/` | `audio.c`, `microphone.c` | ported; the microphone's ring is ours |
| `apx/src/jpeg/hw.rs` | `jpeg.c` | ported |
| `jt5295/src/usb/debug.rs` | `debug.c` | the protocol |
| `jt5295/src/usb/core.rs` | `tusb/dcd_apx.c`, `research/usb-musb.md` | written after it |
| `jt5295/src/usb/video.rs` | `tusb/uac.c` | the microphone's packets, written after it |
| `jt5295/src/watchdog.rs`, `flash.rs`, `pmic.rs`, `battery.rs`, `adc.rs`, `keys.rs`, `lcd.rs`, `sd.rs` | `watchdog.c`, `spi.c`, `power.c`, `battery.c`, `adc.c`, `buttons.c`, `display_st7789.c`, `sd.c` | written after them and this camera's firmware |

**[TinyUSB](https://github.com/hathach/tinyusb)** (MIT licence, [LICENSE-tinyusb](LICENSE-tinyusb)): `dcd_apx.c` is a port of its `dcd_musb.c`, Copyright (c) 2021 Koji Kitayama,
2024 Brent Kowal (Analog Devices, Inc), 2021 Ha Thach.

Others are credited where their work is: Julien Dorra in [pd1000](pd1000/README.md),
[panorama](panorama/README.md) and [face-remix](face-remix/README.md), the last with the detection
models of Nenad Markuš (pico, MIT) and Endre Simo (Pigo, MIT); DejaVu's font in `camera-app/LICENSE-DejaVu`.
