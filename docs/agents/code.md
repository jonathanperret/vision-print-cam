# Changing the SDK, the programs, the emulator or the tools

For a session that changes code here. To only *write a program* with the SDK, [tools/vpc/README.md](../../tools/vpc/README.md) and `rust-sdk/examples` are enough. Kept like [AGENTS.md](../../AGENTS.md): how things are now and how each fact was established, no dates or stories (those go in [docs/history](../history/README.md)).

## Rules

- **Printer**: drive PA9 (strobe) low before PB6 (head supply) is ever raised; the stock firmware leaves PA9 high and RAM images
  inherit it. Do not enable interrupts while PB6 is on. `apx`'s printer module already does this.
- **Leave PE15 alone**: its role is unknown.
- **Which keys are down is decided in one place, `apx::decoder`; no program has its own** (owner).
- **The emulator, its tests and its tools use nothing from `re/`** (owner): what they load or build in is in `dumps/`, the recordings its tests need in `emu/core/testdata/`. Its comments may name a page of `re/` as a source.
- **No special cases for one program in the emulator** (owner). A hardware fact learned or corrected goes into the reference and the emulator together: [research.md](research.md).
- Shared pins: PD13/PD15 are the sensors' I2C and the print head's clock and data; PA7 is the blue LED, the paper sensor and the UART's output.
  Our programs put the UART on no pin (`jt5295/src/console.rs`): their UART log is for the emulator only.
- A program started from the flash finds nothing set up. Every program's start does it when it is not done (`rust-sdk/jt5295/src/cold.rs`, suite `cold`);
  a printing program also calls `printhead::cold_setup` after `strobe_low`.
- In code the BACK key is EXIT and M is MODE.

## Building and checking

- Every image is run in the emulator first: each experiment folder has a `run_emu_checks.sh`. The library and its printer
  driver are tested in detail, in `rust-sdk/devices`; a sample program gets a short run to see that it works, no more (owner).
- There is no check of which registers an image writes, nor of its disassembly (owner's decision).
- **Run the checks on GitHub, not on the owner's Mac, which overheats** (owner): push a branch named `check/...`; it runs every
  suite, on Linux (nothing for a change of notes only, but of the pages of `docs/hardware`, whose assembler examples are then assembled and run: `tools/examples.py`, [research.md](research.md); by hand, `gh workflow run checks.yml`). Locally, only the one suite you need (`tools/checks.sh --build NAME`).
- **A full run of the checks takes at most five minutes, on six machines at most**, so that three pushes run side by side (owner; GitHub runs 20 jobs at once). To stay there:
  nothing runs at real pace (owner); what only waits is skipped (`vpcemu --skip FROM:TO`; not for a program that counts its own frames, nor through a print or a flash write);
  a session ends when what it is for has happened; what is shared is tried once, not in every program; a session starts from a made image, not from what another leaves.
  A suite, or a crate's tests, that passed in the last 14 days with exactly what it would be given now is not run again: the log says `same`, and in which run it passed (`tools/passed.py`, whose
  head says what counts: every file but notes and the sources of other programs, whose built bytes count instead). **A suite that starts to read or compile the sources of another folder gets that
  folder in its `OWN` there.** `gh workflow run checks.yml --ref BRANCH` runs everything whatever passed before. `vpc`, the emulator and the builds of the programs are kept from one run to the next (`.github/actions`, `tools/kept_builds.py`): Cargo builds only what has changed. By hand, and for the web page, everything is built from nothing.
  A suite that has grown long is shared between machines (`NAME:1/2`, [tools/share.sh](../../tools/share.sh)).
  - before adding a session, say what code it alone runs; if another session, or a test on the computer (`rust-sdk/fat/tests`, a game's `core/tests`), runs that code already, do not add it (owner);
  - a print is stopped after a few millimetres (BACK in the camera application, `--paper-sensor out:T` elsewhere), a write to the flash is a few sectors (`nearly` in `rust-sdk/flashwrite/run_emu_checks.sh`); the end of a print is tried with a page of 20 lines (`paperout` in `rust-sdk/devices`) (owner);
  - when a session's keys are moved, compare its log with the one before: a key pressed too early is ignored, and not every check notices;
  - what the caches hold is modelled only in the suites that test the library's transfers and the starting of programs (`suite` in `tools/checks.sh`): it costs a quarter more time (owner).
- **Do not let the checks hold work up** (owner): push once per finished piece of work (runs of a branch go on side by side, six machines each of the 20 there are: cancel
  one that is no longer wanted, `gh run cancel RUN`), and merge to main without waiting when the images have not changed or the new code has been seen working on the camera; the suites
  then run on the `check/...` branch after the merge and you fix what they find. Otherwise merge when green.
- **Everything on the camera is Rust, with no C and no Makefile** (owner), but the game of `doom/image/`, which is C on a Rust library (`rust-sdk/doom-platform`). `cargo vpc` builds, checks and launches: [tools/vpc/README.md](../../tools/vpc/README.md).
  A new program: start from one of `rust-sdk/examples` (with `apx`) or `rust-sdk/example` (the drivers alone). Drivers are polled by `apx::service()`; the one interrupt is timer 2's, which starts a picture at its moment (`jt5295/src/lcd.rs`, `starter`; never while a print runs, which waits for the screen first); what a driver must have called regularly it registers
  itself (`jt5295/src/service.rs`).
- Programs are **stripped ELF files, `NAME.elf`**: a build is in the program's `build/`, which Git ignores. Only the demo is
  kept in Git, `images/demo.elf`, put there by a copy; the web page has the others to download (not those that write the flash). They are made from the linker's output by
  `tools/vpc/src/program.rs`, which describes the format (`tools/program_file.py` still does it for the video clip). It is the only form programs are launched in. The linker's own output,
  with symbols, is `build/...-linked.elf`, a build product left out of Git (`.gitignore`). Source paths in our files are fine (owner); GitHub's checks build every
  program from its sources. Our names are in small letters (owner), but any case must work wherever a name is read. List:
  `rust-sdk/kernel/README.md`. `doom1.wad` is the shareware game data, unmodified (`doom.elf` reads it from `APPS` on the card); the owner agreed to publish it.
- No submodules. `tools/apxtool/` holds the three files of [matu6968/apxtool](https://github.com/matu6968/apxtool) the Python host tools use (`debug.py`, `errors.py`, `system.py`, unmodified from its commit `ae9d505`, with its MIT licence).
- A program built from the same sources is the same bytes on macOS arm64, Linux x64 and Linux arm64 (all of them compared). `tools/vpc/src/link.rs` sees to it: no path of the computer, and crate hashes of its own in the place of Cargo's, which depend on the host.
- Compiler: `rust-sdk/toolchain`, not in Git: `cargo vpc setup` downloads it from this project's releases; `tools/build-toolchain.sh` builds it from its sources (on GitHub, `rust-toolchain.yml`, which publishes it for macOS arm64 and Linux x64 and arm64; elsewhere, yourself: [README.md](../../README.md), "On Linux"). Its GCC is also the C compiler of `doom/image`, with picolibc and libgcc beside it (step `libc`).
- `.venv/`: `uv venv .venv && uv pip install --python .venv/bin/python pyusb pyelftools`.
- The web page (https://code.jonathanperret.net/vision-print-cam/) is rebuilt and published from main by `.github/workflows/pages.yml`, from
  what is committed: it builds the programs there, DOOM too (`make -C doom/image`), so one that does not build stops the page, and so does an example of the hardware reference that does not assemble or run (`tools/examples.py`, its job `examples`); `emu/web/camera.png` is a picture of
  Julien Dorra's mock-up, third-party.

## Where things are

What ran on the real camera, when and with which build: [docs/history](../history/README.md). Marked here only where it has **not** run there.

| Path | What |
|---|---|
| **Host tools** `tools/` | `program_file.py` makes and shows program files, and puts in their picture for the Applications page (`thumbnail.png` in the program's folder); `camusb.py` USB layer and broker; `ramlaunch.py` RAM launcher; `apxd.py` talks to a running image; `camtest.py` runs a test on it from the computer (keys, log, pictures of the screen; any program of ours); `camqueue/` the queue for the camera; `mkcodelaunch.py` makes the video clip that starts a program from the stock firmware (`re/video-codelaunch.md`), with `mkavi.py`; `camput.py` puts files on the card of a camera that stays plugged in, while a program that offers it runs (`camera-app`); `camdump.py` read-only dump (its reader, third-party, in `flash-reader/`) |
| `tools/vpc/`, `tools/usb/` | `cargo vpc`; the USB tools in Rust (`launch`, `broker`, `apxd`, `camdump`), the ones to use. In Python only: `apxd.py call` |
| `emu/` | The emulator, native and in a web page. `vpcemu FILE.elf` for our programs; with no program it boots the flash, the stock firmware by default. No special cases for one program (owner). Its README lists the options, and what is measured, inferred or **invented** Its log names a register with its number, `UART0_BAUD (9084)`: `emu/core/src/regnames.rs` is written by `tools/registers.py write` from `docs/hardware/registers.toml`, never by hand, and a name typed beside a number in a message is checked against it (`python3 tools/registers.py`, a step of the checks). The reference's assembler examples are run in it and compared with what their pages say (`python3 tools/examples.py`, the suite `examples`): a change of a model that changes what an example gives fails there, and the page or the model is then put right ([research.md](research.md)) |
| **Rust** `rust-sdk/` | The drivers, libraries and programs. How Rust is compiled for this CPU: `tools/vpc/README.md` |
| `rust-sdk/jt5295/` | The drivers and the start-up code, one file for each peripheral; tried alone by `drivers` in `devices` (emulator only) and, for the webcam's protocol, on the computer by `webcam-test/` |
| `rust-sdk/fat/` | FAT12/16/32 and exFAT: read, write, format. Tested on the computer against a model, damaged volumes, power cuts, and for FAT the crate `fatfs`; nothing in the tests depends on the system (owner); on the camera with FAT32 only, on a 32 GB SDHC card (owner); no exFAT volume nor SDXC card yet |
| `rust-sdk/apx/` | Our Rust library, on `jt5295` and `fat`: screen, keys (several at once: `multikeys`), sensors, printer, card, flash (read only), USB disk and webcam, JPEG both ways (`jpeg`), the microphone (`mic`) and AVI video (`avi`: recorder and player); tested by `media` in `devices`, shown by `examples/`. Sensors: feature `camera` (`sensor` for a program with its own buffers). Printer: `printhead.rs`, feature `printer`. `apx.ld`: the one linker script of all the programs but the launcher (memory map at its top); `tools/`: checks of what is printed |
| `rust-sdk/examples/` | One short program for each thing `apx` does, to learn from and to copy. A new part of the library gets one, written as an application is: with `apx` alone, no file of the library included, no stand-in. `cargo vpc build` builds them and the suite `sdk-examples` starts them, so a change that breaks one is to be followed by its repair in the same commit. Not run on the camera |
| `rust-sdk/kernel/` | Starts the programs of the card's `APPS` folder for `camera-app` (Applications), which carries it, and stays in RAM from `0x023f9000` while one runs: POWER held 1 s (`apx::Board::quit_asked`, the picture closing into the eye of a face; then `apx::exit()`) comes back to `APPS/camera.elf`, or restarts the camera without one; started from the flash, to the application there, unpacked again with the face on the screen and no restart (a loader of 8 KB at `0x023e9000`); the restarts: emulator only. A program launched over USB has no kernel: its end turns the camera off. `re/video/MOV00001.AVI` starts `camera-app` from the card alone; a change to `kernel/` changes `camera.elf` and the clip |
| `rust-sdk/demo/`, `preview-rs/` | Demo; live preview |
| `rust-sdk/bracket/` | HDR photos: takes bursts at several exposures and HDR photos (`Camera::take_hdr`, `apx/src/hdr.rs`, feature `hdr`); `docs/history/bracket.md` has what the exposure registers do, measured. |
| Keys: calibration, detection | The camera application's settings, "Calibrate keys" (`camera-app/src/calibrate.rs` on `apx::calibrator`), save it in the flash (`re/flash-replacement.md`, "The settings in the flash") or as `/KEYS.CFG` on the card, which the driving games and DOOM read (`apx::multikeys::calibration`). That page has not run on the camera. |
| `rust-sdk/devices/` | Example using sensors, printer, card and flash together |
| `rust-sdk/camera-app/` | The camera's own application, the stock firmware's functions in Rust: photo, video, play back, applications, settings, USB disk, webcam. Meant to take the flash's place. What has not been tried on the camera: its README |
| `rust-sdk/pd1000/` | Pocket Dimensional 1000, port of Julien Dorra's own version for this camera (their commit `456fe5a`), with nothing of ours added to the game (owner); the species met are kept in `APPS/pd1000.sav` on the card |
| `rust-sdk/panorama/` | Panorama, port of Julien Dorra's program (their commit `50d67b6`): 2 to 20 shots joined and printed as one strip, with nothing of ours added. Its long prints use `apx`'s feature `print-rows`: lines made one by one, no page, up to 8786 |
| `rust-sdk/face-remix/` | Printer Cam Face Remix (Cadavre exquis), port of Julien Dorra's program (their commit `ee97a3a`): two portraits mixed three ways and printed on one strip, with nothing of ours added |
| `rust-sdk/drive/` | Sunday Drive, a 3D driving game, in French |
| `rust-sdk/windup/` | Windup Post, a game of parcels in a toy town seen from above, with pictures taken by the player and a printed sheet, in French or English |
| `rust-sdk/pagaille/` | La Grande Pagaille, races in odd vehicles on eight circuits, in French, in the spirit of Big Red Racing (1995). Not played on the camera yet |
| `rust-sdk/doom-platform/` | What a program in C needs, as a static library on `apx`; `platform.h` is the interface |
| **DOOM** `doom/image/` | An example program: a Makefile that builds it, and the data of the nine shareware levels for the card, from the owner's fork `Action_Digital_Kids_Camera_DOOM` (branch `doom1-wad`; not a submodule; **do not delete it**, it is the published image's GPL source). |
| `tools/apxtool/` | Third-party: the part of the USB host library apxtool that `apxd.py` uses |
