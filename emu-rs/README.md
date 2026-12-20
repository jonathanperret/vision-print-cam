# emu-rs: the camera emulator in Rust, native and in a web page

A port of the C emulator in [../emu](../emu/README.md) (`vpcemu`) for the Vision Print Camera 211646 (AppoTech JT5295). It runs our
unmodified DOOM image. One core crate serves two front ends: a headless command line used for checking, and a WebAssembly build shown
by a small static page. Nothing here talks to USB or to the real camera. What is modelled, and where each fact comes from, is in the
C emulator's README; this port changes none of it.

State on 2026-12-20: the native build and the wasm build give the same pictures, sound and machine state as the C emulator on a
scripted session (see "What is checked"). The page was only run in headless Chrome: **nobody has looked at the live page, played it or
heard its sound yet.**

## Layout

| Path | What |
|---|---|
| [core/](core/src/lib.rs) | `vpc-core`: CPU ([cpu.rs](core/src/cpu.rs)), SoC registers and peripherals ([soc.rs](core/src/soc.rs)), panel ([panel.rs](core/src/panel.rs)), RAM launch ([launch.rs](core/src/launch.rs)). `no_std` + `alloc`, no dependencies, no platform code: log lines, UART lines and audio samples leave through the `Host` trait |
| [cli/](cli/src/main.rs) | `vpcemu-rs`: headless command line with the C emulator's scripted options; its own small PNG writer ([png.rs](cli/src/png.rs)) |
| [wasm/](wasm/src/lib.rs) | `vpc-wasm`: the core behind about thirty plain C-ABI exports. No wasm-bindgen, no imports |
| [web/](web/index.html) | The page: [index.html](web/index.html), [style.css](web/style.css), [app.js](web/app.js) (screen, keys, pacing, files), [vpc.js](web/vpc.js) (glue to the module, shared with the node check), [audio-worklet.js](web/audio-worklet.js). No framework, no bundler. `web/vpc.wasm` and `web/assets/` are build products and git-ignored |
| [build-web.sh](build-web.sh) | Builds `web/vpc.wasm` |
| [copy-assets.sh](copy-assets.sh) | Copies `doom.manifest.json`, the segment files it names and `doom1_e1m1.wad` from the firmware build outputs into `web/assets/`, and, when it has been built, the Rust example image (`hello-rust.manifest.json` and its segments, from `../rust-sdk/example/build/` or `$RUST_IMAGE_DIR`) into `web/assets/rust/` |
| [serve.py](serve.py) | Local server on 127.0.0.1 with auto-reload |
| [tools/](tools/check-equivalence.sh) | The checks: [session.sh](tools/session.sh) (the scripted session), [run-session.sh](tools/run-session.sh), [compare.py](tools/compare.py), [node-run.mjs](tools/node-run.mjs), [check-equivalence.sh](tools/check-equivalence.sh), [browser-check.mjs](tools/browser-check.mjs), [c-trace.patch](tools/c-trace.patch) |
| [shots/](shots) | Screenshots from the checks |

`web/assets/` must stay out of git: the WAD is id Software's. The page needs **neither the flash dump nor the BootROM**, and the
scripts copy neither. The DOOM image reads no byte of the BootROM area and exchanges 6 bytes with the SPI flash in the 14 s session
(the JEDEC id, which the model answers by itself); it never reads flash contents. In the core both are optional (`load_rom`,
`load_flash`); without them the BootROM area reads zero and the flash reads `ff`, as in the C emulator when its files are missing.

## Build

Needs Rust (1.100 here) and, for the page, the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).
No crates are downloaded: the workspace has no dependencies outside itself.

    cargo build --release -p vpcemu-rs     # native: emu-rs/target/release/vpcemu-rs
    ./build-web.sh                         # wasm: emu-rs/web/vpc.wasm (about 120 KiB)
    ./copy-assets.sh                       # the image and the WAD into emu-rs/web/assets/

(all three from `emu-rs/`). The firmware itself is not built here; the existing outputs in
`Action_Digital_Kids_Camera_DOOM/firmware/build/vision-211646/` are used.

## Run

Native, headless (times are emulated seconds; the image's UART console and the emulator's log go to stderr as in the C emulator):

    target/release/vpcemu-rs doom --seconds 12 --shot 3.5:/tmp/title.png \
        --key 4:PRINT:0.2 --key 5:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 7:SHUTTER:0.2 --shot 10:/tmp/e1m1.png --wav /tmp/doom.wav

Options: `--seconds N`, `--key T:NAME:D`, `--shot T:FILE.png`, `--shot-every S:PREFIX`, `--wav FILE`, `--scale N`, `--manifest FILE`,
`--wad FILE`, `--no-wad`, `--flash FILE`, `--no-flash`, `--ram-zero`, `-v`, `-vv` as in the C emulator, plus `--bootrom FILE`,
`--no-bootrom`, `--root DIR` (the project folder, otherwise found from the program's path) and `--trace` (after each screenshot: cycle
count, PC, hashes of picture, RAM and registers). Not ported: the SDL window and the `loader` mode (the first-light payload's pipe).

The page (DOOM by default; the menu in the bar, or `?prog=rust`, runs the Rust example of [../rust-sdk](../rust-sdk/REPORT.md) instead, without a WAD; SHUTTER makes it panic on purpose):

    ./serve.py                             # then open http://127.0.0.1:8642/   (--port N for another port; Ctrl-C stops it)

The server binds to 127.0.0.1 only, sends `.wasm` as `application/wasm`, disables caching, and **reloads the page by itself when
any file under `web/` changes** (also after `./build-web.sh`): `/__reload` is a server-sent event stream giving a fingerprint of the
tree, and the page reloads when it changes. The page also works from any other static server (without the reload).

If `web/assets/` is empty or the page is opened with `?pick`, it asks for the files instead: drop them on the page or use "Files…",
all at once or one by one: `doom.manifest.json`, the `doom.segment*.bin` files it names, and a DOOM IWAD (`*.wad`).

### Keys

| Keyboard | Camera key | In the game | In a menu |
|---|---|---|---|
| Up, W | UP | forward | up |
| Down, S | DOWN | backward | down |
| Left, A | BACK | turn left | back |
| Right, D | M | turn right | enter |
| Space, Ctrl | SHUTTER | fire | enter |
| Return, E | PRINT | use / open | value - |
| Esc, P, Tab | POWER | tap: next weapon; hold 0.65 s: menu; hold 3 s: power off (the emulator stops; "Restart" starts again) | |

The same keys are on the page as buttons placed as on the camera (UP, DOWN, POWER left of the screen; BACK, M, PRINT right of it;
SHUTTER on top), for mouse and touch. One key at a time: the key pressed last wins, as in the C emulator. Sound starts at the first
key press or click (browsers demand a user gesture); the "Sound" button mutes. The line under the screen shows frames per emulated
second, emulated speed against the wall clock, the CPU clock and the time one screen refresh spends emulating.

Pacing: each animation frame runs the emulated time the wall clock has advanced, at most 50 ms; beyond that (slow machine, hidden
tab) emulated time is dropped rather than caught up. The C window uses 100 ms; 50 keeps the keys more responsive when the host is slow.

## What is checked

`VPC_TRACE=1 tools/check-equivalence.sh C_VPCEMU OUTDIR` runs one scripted session (14 emulated seconds: title, menu, new game,
E1M1, walk, turn, fire, weapon key; ten screenshots; WAV) in the C emulator, the native build and the wasm build under node, then
compares. The C side was a copy of `../emu` built in a scratch folder (headless, `make SDL_LIBS= SDL_CFLAGS=`), with
[tools/c-trace.patch](tools/c-trace.patch) applied so that it prints its cycle counter and hashes. Results of 2026-12-20:

- **C against native Rust**: the ten screenshots are pixel-identical, the WAV is identical (224,001 samples, 182,704 of them
  non-zero), and stderr is identical line for line after removing program name, file paths and host timing: 210 UART lines with
  their emulated timestamps, the emulator's own log lines, and at each screenshot time the same cycle count, PC, frame and pixel
  counts and the same hashes of the picture, the 4 MiB of RAM and the 32 registers.
- **Native Rust against wasm (node)**: the same trace lines (cycle count, PC, picture, RAM and register hashes) at the ten times.
- **Page in headless Chrome** (`node tools/browser-check.mjs OUTDIR`, own throw-away profile, sound muted): the image starts by
  itself from the fetched assets; key presses sent to the page reach E1M1 and walk, turn and fire; the picture is on the canvas
  (screenshots in [shots/](shots)); sound start is reported after the first key (the worklet loaded and connected); an on-screen key goes
  down and up with the mouse; touching `web/style.css` reloaded the page; with `?pick`, four files given through the file input
  start the image; no console error, warning or exception.

Speed on 2026-12-20, on an 8-core Apple Silicon Mac that other jobs kept heavily loaded (load average 20 to 170), so counted in
CPU time, not wall time; wall-clock figures from that day mean nothing (0.1x to 1x for all three):

| | CPU seconds for 5 emulated seconds | Emulated seconds per CPU second |
|---|---|---|
| C emulator, `-O3` | 2.10 | 2.4 |
| `vpcemu-rs`, release | 2.48 | 2.0 |
| wasm under node 24 (including start-up and hashing) | 3.06 | 1.6 |

Headless Chrome, at load average about 60, spent 8 to 13 ms emulating per 16.7 ms screen refresh and showed 100 % speed and 35 frames
per emulated second, apart from the first seconds after loading and one second at 62 % when the sound started.

## What is not checked

- Nobody has seen or played the live page; it was only run in headless Chrome. Sound was never heard: only that the audio path
  starts without error and that the samples are the C emulator's.
- Touch input (the buttons use pointer events; only a mouse press was simulated), drag and drop (only the file input), Safari and
  Firefox, phones, a server other than `serve.py`.
- Sound quality in the page: the worklet resamples 16 kHz by linear interpolation and keeps 60 to 250 ms queued; when the page
  runs below 100 % speed the sound must break up.
- Speed on a slower machine. There is no frame skipping and no shortcut for idle loops: every instruction is interpreted.
- Only the DOOM image and this one session were compared. Code paths the session does not reach (exceptions, flash program and
  erase, 18-bit pixels, the PIO-only screen path of the first-light payload, power-off) were ported line by line but not exercised
  against the C emulator.
- Everything listed as unverified in the C emulator's README (instruction timing beyond the calibration loop, frame transfer
  time, YUV arithmetic, panel details) is unverified here in exactly the same way.

## Differences from the C emulator

- The flash copy is only allocated if an image programs or erases it; reads without a dump give `ff` either way.
- If the compositor's chroma plane is narrower than the picture, the C code reads past the row through a raw pointer; here a read
  past the end of the memory area gives 0. The SDK never sets it up that way.
- `log_once`, the UART line buffer and the audio queue are the same fixed sizes; the core counts BootROM reads, flash bytes and
  register accesses for the final report line.
- The interpreter keeps the registers in a local copy and reaches RAM through a raw pointer inside `Emu::run` (each access after
  its own bounds check); the rest of the core is safe Rust.
