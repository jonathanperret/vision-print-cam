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
