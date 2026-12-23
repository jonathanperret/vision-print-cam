# SD driver pins and clocks on the 211646: SDK vs stock

Static analysis only, 2026-12-21 (cloud session, no hardware). Sources: `re/stock-211646.dis` (this camera's stock firmware),
`appotech-sdk/src/sd.c` at submodule commit `2ba7db6`, `boards/vision-211646/board.h` (`APX_SD_BUS_WIDTH_MAX 1`).
Calling convention as in AGENTS.md: no delay slots, arguments are set before the `l.jal` (checked here: every call below
has `r3`/`r4`/`r5` loaded in the instructions just before it, and `re/calls.py` reads them the same way).

**Verdict: safe as far as pins go.** With this board.h the SDK's SD init writes only PA0..PA2 (bank A bits 0..2), mux
`0x8344` bit 16, clock gate `0x8840` bit 22 and `0x9280` bit 12, all read-modify-write. No printer pin (PB6 PA9 PB5 PD13
PD15 PD0 PE10 PA3 PE11 PA7 PA6), no PE15, PB0 or PB1. Two small differences from stock, both on PA1/PA2 (below).

## Stock (this firmware)

Mapped from the Action Vision with `re/lookup.py vision mine`: width routine `0x02050d58` -> `0x0205c77c`, receive DMA
`0x02050d9c` -> `0x0205c7c0`, clock set `0x020510a8` -> `0x0205cacc` (exact matches). Controller init and card init do not
match byte for byte; found by structure:

- **Controller init `0x0205c39c`** (arg `r3&0xff` = four-bit flag), sole caller `0x0203675c` in card init `0x0203670c`.
- **Card init `0x0203670c`** passes its own `r3` through. Its three callers all load `r3=0` just before the call:
  `0x0200d450/0x0200d454`, `0x0200d4c0/0x0200d4c4`, `0x02017644/0x02017648`. No pointer to it, to `0x0205c39c` or to
  `0x0205c77c` exists in the image (byte search). The width routine `0x0205c77c` is called at `0x02036b08` (r3 = r14 = 0)
  and `0x02036b38` (r3=0). So, as on the Action Vision and Silvergear, **the four-bit branch is unreachable**.

Helpers (read in full):

| Helper | Effect |
|---|---|
| `0x02027730(n, on)` | `0x8840` (n<32) bit n: on=1 clears it (gate on, active low), on=0 sets it |
| `0x02027eb8(n, v)` | `0x9280` bit n = v |
| `0x02027f98(sel, v)` | mux table at `0x0206a26c`; selector 7 = `0x2028090`: `0x8344` bit 16 = v&1 |
| `0x02028568(g, m, v)` | `0x8100+4g`: v!=0 sets mask, v=0 clears |
| `0x02028280(g, m, v)` | `0x8080+4g` mask = v bit 0 (pull-up), `0x80c0+4g` mask = v bit 1 (pull-down) |
| `0x020281dc(g, m, v)` | `0x8040+4g`: v=1 sets mask (input), v=0 clears (output) |

One-bit path of `0x0205c39c` (r3=0), in order:

| Addr of call | Call | Register effect |
|---|---|---|
| `0x0205c3b8` | gate(22, 1) | `0x8840` &= ~(1<<22) |
| `0x0205c3c4` | (12, 1) | `0x9280` \|= 1<<12 |
| `0x0205c3d0` | mux(7, 1) | `0x8344` \|= 1<<16 |
| `0x0205c3e8` | (0, 7, 1) | `0x8100` \|= 0x7 (PA0..2) |
| `0x0205c3f8` | (0, 7, 1) | `0x8080` \|= 0x7, `0x80c0` &= ~0x7 |
| `0x0205c408` | (0, 4, 0) | `0x8040` &= ~0x4 (PA2 output) |
| `0x0205c488` (via `l.j 0x205c480`) | (0, 2, 1) | `0x8040` \|= 0x2 (**PA1 input**) |
| `0x0205c48c..4d8` | | `9880`=0, \|=0x42, &=0x7fffcfff; `9888`=239; `9884` &= ~0x40; `9880` \|= 1 |

Not taken (four-bit, `0x0205c418..0x0205c488`): `0x8100`/`0x8080` mask 0xf on bank A and 0xc00 on bank E, `0x8040` PA2 output,
PA1+PA3 input, PE10/PE11 input: i.e. **PA3, PE10, PE11, the motor phases**. Never reached by stock.

Stock never writes PA2's latch (`0x8000` bit 2): no call of the level helpers `0x020283dc`/`0x02033238` with bank 0 and
bit 2 in a constant mask (`re/calls.py`); a few calls have computed arguments (`0x02030008..0x02030164`, the LCD area),
not checked. Card init and controller code (`0x0203670c..`, `0x0205c39c..0x0205cb78`) call no other GPIO helper; its
other calls are the SD command/DMA routines, the watchdog feed `0x02027f48` and timers. Shutdown `0x0205c4f0`: `9880`
&= ~1, `9884` \|= 0x28000, `9880` &= ~0x301, gate(22, 0) (sets `0x8840` bit 22); no pin restored. The sd-card device
open `0x02002428` returns 0, ioctl `0x02002690` calls `0x02036c2c`; neither touches a pin (no card-detect GPIO).
Speed `0x0205cacc` (called at `0x02036b54` with 48 MHz, 24 MHz): if CMD6 (`0x0205c9e8`: `0x00ffff01` then `0x80ffff01`)
succeeds, `9880` \|= 0x80000000, \|= 8, `9888` = 144M/48M-1 = 2; else `9880` &= ~8, `9888` = 5.

## SDK, `sd.c` built for vision-211646

`#if APX_SD_BUS_WIDTH_MAX>=4` blocks (lines 160-226 `wide_pins`/`negotiate_wide`, 290-293, 592-594) are not compiled, so
no code in the image can touch PA3/PE10/PE11. `APX_SD_HIGH_SPEED` defaults to 1 (line 24). `sd.c` calls no `apx_gpio_*`.

`sd_init_once` (lines 227-249), all read-modify-write:

| Line | Write | Stock |
|---|---|---|
| 229 | `0x8840` &= ~(1<<22) | same |
| 230 | `0x9280` \|= 1<<12 | same |
| 232 | `0x8344` bit 16 = 1 | same |
| 235 | `0x8100` \|= 7 | same |
| 236 | `0x8080` \|= 7 | same |
| 237 | `0x80c0` &= ~7 | same |
| 241 | `0x8000` &= ~4 (PA2 latch low) | **stock writes nothing** |
| 242 | `0x8040` &= ~6 (PA1 and PA2 outputs) | **stock: PA2 output, PA1 input** |
| 243-249 | `9880`=0, =0x42, &=0x7fffcfff; `9888`=255; `9884`=0; `9894`=0; `9880` \|= 1 | stock divider 239 (600 kHz vs 562.5), clears only `9884` bit 6, no `9894` write |

Speed (lines 302-309): bit 31 then bit 3 then divider 2 for 48 MHz, else bit 3 cleared and divider 5 (24 MHz,
`divider_for`, lines 61-65): same as stock. CMD6 arguments `0x00ffff01`/`0x80ffff01` (line 142): same.
`apx_sd_shutdown` (588-597): `9880` &= ~7 (bit 2 is clear anyway), `9884`=0x28000, `9894`=0; it does not gate the clock
off (stock does) and restores no pin (neither does stock). Everything else in `sd.c` writes only `0x9880..0x989c`.

## Differences

1. **PA1 direction.** SDK makes PA1 an output, stock makes it an input. PA1 is routed to the controller (`0x8100` bit 1)
   in both. The SDK value is the one measured working on the Action Vision (`research/sd.md`
   "Board-specific pin finding": stock 123b, 123d failed, 1239 works); not tried on this board. Not a forbidden pin.
   Inference: harmless while the pad is under the peripheral; to match stock exactly, change line 242 to `&~4u` and
   add `|2` (one-line change).
2. **PA2 latch.** SDK drives it low explicitly; stock only makes PA2 an output and keeps whatever latch it has. If
   stock's latch is 0 (likely: the Action Vision needed it low for CMD8, inference) the write changes nothing.
   Not checked: the value of `0x8000` under stock on this camera (no logged snapshot covers bank A).
3. Clock: initial divider 255 vs 239, `9884` written whole, extra `9894`=0, no clock gating at shutdown. SD controller
   only, no pins.

## Things around it

- The SD waits call `apx_usb_poll`, `apx_buttons_poll`, `apx_maintenance` (sd.c line 76). The button driver's init
  configures PB1 as an input (`APX_BUTTON_AUX_INPUT_MASK 0x0002`, as the stock ad-key open does), but that is the button
  module, already used by the preview and DOOM images, not the SD driver; `apx_buttons_poll` only reads.
- `board.h` uses `#ifndef APX_SD_BUS_WIDTH_MAX`: a `-DAPX_SD_BUS_WIDTH_MAX=4` on the command line would compile the
  four-bit probe and route PA3/PE10/PE11 (motor phases). Never build with it for this board.
- When the camera came up in mass-storage mode, stock has already run this init, so most SDK writes are no-ops (inference;
  the loader-state snapshot in `logs/lcdprobe-*.json` shows `0x8840` = `0x8000`, bit 22 clear, i.e. gate on).

## FatFs: does mount or reading write to the card?

`fatfs_diskio.c` is a thin wrapper (`disk_write` -> `apx_sd_write`, line 24-30). FatFs R0.16 is built read-write
(`ffconf.h`: `FF_FS_READONLY 0`, `FF_USE_MKFS 1`, `FF_FS_EXFAT 1`).
- `apx_storage_mount` (`src/storage.c` 16-22): `apx_storage_unmount` (sync only if already mounted), `apx_sd_init`,
  `f_mount(...,1)`. Mounting only reads (VBR/FSInfo); it sets `fsi_flag` 0x80 or 0 (ff.c 3588, 3651), never dirty.
- Unmount/`_exit` sync (`storage.c` 23-33, `posix_fatfs.c` 335) calls `sync_fs` (ff.c, from line 1117): writes only if the
  window is dirty (`wflag`) or `fsi_flag == 1`; otherwise only `CTRL_SYNC` -> `apx_sd_sync` (stream stop + CMD13, no write).
- `open(O_RDONLY)`/`read`/`close`/`opendir`: no write (close syncs only a modified file).
- Writes would come from: `open` with `O_WRONLY/O_RDWR/O_CREAT`, `write`, `unlink`, `rename`, `mkdir`, `f_getfree`
  (sets `fsi_flag |= 1`, ff.c 5039, so the next sync rewrites FSInfo on FAT32; `posix_fatfs.c` does not call it), and
  `storage.c`'s USB command handler (format line 44, unlink/setlabel line 132). Avoid those, or build FatFs with
  `FF_FS_READONLY 1`, for a guaranteed read-only image.
