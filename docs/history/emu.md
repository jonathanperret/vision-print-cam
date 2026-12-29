# The emulator: history

Moved here from [its README](../../emu/README.md) on 2026-12-26, as it was written. Not instructions.

The folder was `emu-rs/` and the program `vpcemu-rs` until 2026-12-23. It began as a port of a C emulator (then also `emu/`, `vpcemu`) and of the experiments' copies of it (`*/emu-copy/`); those were retired and
removed on 2026-12-21, once this one did everything they did with the same results (see "What is checked"). They are in the Git
history (last in commit `0b270b0`). The C emulator's SDL window was not ported: the page replaces it.

State on 2026-12-20: the native build and the wasm build give the same pictures, sound and machine state as the C emulator on a
scripted session. The page was only run in headless Chrome: **nobody has looked at the live page, played it or heard its sound yet.**

Until 2026-12-23 the built page was kept in a `gh-pages` branch.

## The SD card model

Checked on 2026-12-21 with three SDK images built for this board: `examples/sd-boot` lists
`0:/APPS/pd1000.elf` (made by `../rust-sdk/pd1000`) and starts it on SHUTTER, and by itself
through `AUTOBOOT.TXT` (behind an MBR and on a bare volume); `examples/sd-write-test` (built with `APX_WT_START_SECONDS=1
APX_WT_FILE_MIB=3`, partition at sector 63) passes its 22 steps with no error or retry, raw CMD24/CMD25 and FatFs files, and leaves the
MBR and the gap as they were.

## What was checked

The rest of this section: by hand only since 2026-12-23 (owner), for work on the emulator that should change nothing, such as making it faster
(the script says how):
`tools/check-equivalence.sh OUTDIR` runs one scripted session ([tools/session.sh](../../emu/tools/session.sh), 17 emulated seconds of `doom.elf`;
ten screenshots; WAV) in the native build and the wasm build under node, and compares the native run with
[tools/session.ref](../../emu/tools/session.ref), recorded with this emulator on 2026-12-23. The earlier recording came from the C emulator, before its
removal on 2026-12-21, and matched until the DOOM image itself changed. When the emulator was changed to take one file format for programs only (`.APX`, until 2026-12-24), the other ten
programs and the stock firmware gave the same machine state (cycle count, PC, picture, RAM and registers) as before. Recorded once more when the
camera's measured timing went in, the same day. Results of 2026-12-20,
when both emulators still existed:

- **C against native Rust**: the ten screenshots are pixel-identical, the WAV is identical (224,001 samples, 182,704 of them
  non-zero), and stderr is identical line for line after removing program name, file paths and host timing: 210 UART lines with
  their emulated timestamps, the emulator's own log lines, and at each screenshot time the same cycle count, PC, frame and pixel
  counts and the same hashes of the picture, the 4 MiB of RAM and the 32 registers.
- **Native Rust against wasm (node)**: the same trace lines (cycle count, PC, picture, RAM and register hashes) at the ten times.
- **Programs in wasm (node, no browser)** (`node tools/program-check.mjs`): the Rust example draws its picture and panics on SHUTTER, the
  Rust demo shows its menu and opens FIRE, the launcher lists the two programs of its memory card and starts one: console text and picture, at fixed emulated times.
- **Page in headless Chrome** (`node tools/browser-check.mjs OUTDIR`, own throw-away profile, sound muted): the image starts by
  itself from the fetched assets; key presses sent to the page reach E1M1 and walk, turn and fire; the picture is on the canvas
  (screenshots in `OUTDIR`); sound start is reported after the first key (the worklet loaded and connected); an on-screen key goes
  down and up with the mouse; touching `web/style.css` reloaded the page; `?prog=` and
  the menu choose the program; no console error, warning or exception.
  It waits in emulated seconds, so a slow machine does not fail it (tried with the browser slowed to about 40% of real speed).

Speed on 2026-12-20, on an 8-core Apple Silicon Mac that other jobs kept heavily loaded (load average 20 to 170), so counted in
CPU time, not wall time; wall-clock figures from that day mean nothing (0.1x to 1x for all three):

| | CPU seconds for 5 emulated seconds | Emulated seconds per CPU second |
|---|---|---|
| C emulator, `-O3` | 2.10 | 2.4 |
| `vpcemu`, release | 2.48 | 2.0 |
| wasm under node 24 (including start-up and hashing) | 3.06 | 1.6 |

Headless Chrome, at load average about 60, spent 8 to 13 ms emulating per 16.7 ms screen refresh and showed 100 % speed and 35 frames
per emulated second, apart from the first seconds after loading and one second at 62 % when the sound started.

- **The experiments** (2026-12-21): each `run_emu_checks.sh` of sensorid, preview, printer1 to printer4 was run with its C copy, then
  with this emulator: the same verdicts ("problems: none" everywhere), and every aggregated write list, report, phase trace and head
  check file identical, every screenshot pixel-identical. The logs differ only by this emulator's own summary lines and by which
  registers the "unmodelled SPR" log lines name (the copies listed slightly different registers as known). A printer4 run's write
  trace (5.1 million lines) and head log were also compared byte for byte: identical.
- **The paper**: the printer4 run draws its 48-line pattern with "HELLO" readable, plus the 80-line feed (128 dot rows); the page shows
  it after PRINT and empties it on Tear off (browser check). Not compared with a real print beyond that orientation.

## What is not checked

- Nobody has seen or played the live page; it was only run in headless Chrome. Sound was never heard: only that the audio path
  starts without error and that the samples are the C emulator's.
- Touch input (the buttons use pointer events; only a mouse press was simulated), drag and drop (only the file input), Safari and
  Firefox, phones, a server other than `serve.py`.
- Sound quality in the page: the worklet resamples 16 kHz by linear interpolation and keeps 60 to 250 ms queued; when the page
  runs below 100 % speed the sound must break up.
- Speed on a slower machine. There is no frame skipping and no shortcut for idle loops: every instruction is interpreted.
- Against the C emulator, only the DOOM session, the experiments' checks and the first-light payload were compared. Code paths the session does not reach (exceptions, flash program and
  erase, 18-bit pixels, the PIO-only screen path of the first-light payload, power-off) were ported line by line but not exercised
  against the C emulator.
- Everything listed as unverified below (instruction timing beyond the calibration loop, frame transfer
  time, YUV arithmetic, panel details) is unverified here in exactly the same way.

## Differences from the C emulator

- The flash copy is only allocated if an image programs or erases it; reads without a dump give `ff` either way.
- The compositor is written anew from what the camera does (2026-12-26). A read past the end of the memory area gives 0.
- `log_once`, the UART line buffer and the audio queue are the same fixed sizes; the core counts BootROM reads, flash bytes and
  register accesses for the final report line.
- The interpreter keeps the registers in a local copy and reaches RAM through a raw pointer inside `Emu::run` (each access after
  its own bounds check); the rest of the core is safe Rust.

## Where `emu/README.md` spoke of the C SDK

The lines as they were until 2026-12-26:

- | [cli/](../../emu/cli/src/main.rs) | `vpcemu`: headless command line with the C emulator's scripted options, the bench models; its own small PNG writer ([png.rs](../../emu/cli/src/png.rs)) |
- | Hardware JPEG decoder (0xc000..): baseline 4:2:0 / 4:2:2, tables from 0x66400, output NV21, done at once, interrupt line 22 | the SDK's reading of the block (re/soc/jpeg.md, src/jpeg.c) and this camera's driver (0x02031c80..0x02032570); nearest-pixel scaling and the timing are **invented** (core/src/jpeg.rs). Shows the boot logo |
- | Supply at power-on | a start from the flash finds the power chip as after a power-off (0x40 = 02, 0x44 = 10, from the SDK's notes; the other bits the stock firmware sets are clear: **inferred**), and the lab sensors require PM 0x58 bit 3 and 0x40 bit 4. In stock mode they also require SPR 0x8868 bit 5 (selector 0, [already on before the stock probe](../../re/sensor/sensorid.md)). This dependency is **inferred**. A sensor asked less than 500 ms after selector 0 comes on does not answer: **invented**, below the 525 ms that Julien Dorra's program waits on the camera. Prompted by Julien Dorra's report of a program whose sensors worked in RAM but not from the flash; which bit really feeds them is unknown. RAM launches start with the supplies and selector 0 on, as after the stock boot. A sensor addressed without it is reported in the log |
- | SD card: with `--sd IMAGE` the bench's card (invented) takes the SD registers; without, a card that never answers (bits 16 and 19 of 0x9880, as research/sd.md records bit 19) | **invented** |
- exactly the plain one (the DOOM session is unchanged). Each option also has the name of the environment variable the experiments'
  C copies read, so their scripts set `VPCEMU_*` as before:
- | `--usb DIR` | | a computer on the USB cable (core/src/usbhost.rs): the MUSB registers and packet RAM as the SDK's driver uses them, and a host that enumerates, asks the debug link, reads and writes a disk, takes video frames (written to DIR as JPEG) and sound (audio.raw), then stops as if unplugged | the host follows the USB standards; the controller is **invented** from appotech-sdk/src/tusb/dcd_apx.c; no timing, no errors |
- | `--usb DIR` | | a computer on the USB cable (core/src/usbhost.rs): the MUSB registers and packet RAM as a driver uses them, and a host that enumerates, asks the debug link, reads and writes a disk, takes video frames (written to DIR as JPEG) and sound (audio.raw), then stops as if unplugged | the host follows the USB standards; the controller is **invented** from appotech-sdk/src/tusb/dcd_apx.c; no timing, no errors |
- The SD card (`--sd`): both the controller and the card are **invented**, written from what the SDK driver
  ([sd.c](https://github.com/jonathanperret/appotech-sdk/blob/vision-211646/src/sd.c)) and its notes ([research/sd.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/sd.md), which decode
  the stock firmware's use of the controller) expect; nothing here was measured, so it shows that the driver, FatFs and what sits on
  them work against the driver's own reading of the hardware, not that the hardware behaves so. The register reading is in the "SD card"
- (pd1000 itself also wants the photo-print and pd1000 bench: `VPCEMU_SPR` as `PD1000_LAB` in [web/app.js](../../emu/web/app.js), `VPCEMU_TIMER3=1
- SHUTTER on top), for mouse and touch. One key at a time: the key pressed last wins, as in the C emulator. Sound starts at the first
- tab) emulated time is dropped rather than caught up. The C window uses 100 ms; 50 keeps the keys more responsive when the host is slow.
- **Exceptions**: the SDK's layout (sdk/src/exception.c): 16-byte slots at address = vector number (0x20 bus error, 0x70 illegal
- launches: the SDK is polled throughout and keeps the interrupt mask (SPR 0x4800) closed.
- (logs/lcdprobe-20261220-165202.json, "before"), the PM chip likewise, plus the 96 MHz PLL pair and timer set-up that sdk/src/clock.c
    insists on. RAM outside the windows is filled with pseudo-random bytes (on the camera it holds old data).
- Otherwise one cycle per instruction, three more for a taken branch or jump. That reproduces both figures research/clock.md gives for
    the SDK's calibration loop (2390 ticks at 96 MHz, 1593 at 144 MHz) exactly. The CPU frequency follows the PLL1 coefficient (SPR
- queue of sdk/src/audio.c).

## The BootROM's hidden first KiB

Until 2026-12-26 it was compiled into the emulator, as a table in `emu/core/src/hidden.rs`. The same 256 words are now in `dumps/bootrom-hidden.bin`. Both it and
`dumps/bootrom.bin`, until then a file read at each start, are built into the emulator from there; the programs of the web page, which had no BootROM, have it too. The stock firmware's first 5 seconds and a start with no flash came out the same with both (same `--trace` hashes).

`mkcodelaunch.py` and `mkavi.py` were in `re/video/` until the same day, and are in `tools/` since the emulator uses nothing from `re/`.
