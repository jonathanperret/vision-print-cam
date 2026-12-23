# Running our own code on the Vision print camera (211646)

The "Vision instant camera en printer" is a kids' camera with a built-in thermal printer, sold by Action
(article 3222538, label "Print Camera, Model No. 211646"). This repository holds the tools and notes used to
run our own programs on it, loaded into RAM over USB. Nothing here writes to the camera's flash: a power
cycle brings the original firmware back.

What works on the real camera:

- reading the flash and the BootROM over USB, read-only;
- a first-light test that drives the screen from a 1.7 KB payload;
- DOOM (the first map), with sound effects and FM music, at 35 frames per second;
- live preview from both image sensors, about 12 frames per second, without tearing;
- the thermal printer: paper feed, a test pattern, then a photo taken with the camera and printed;
- programs written in Rust over the C SDK: a demo, the live preview, an example that uses the sensors, printer, memory card and
  flash (read only) together, and Pocket Dimensional 1000, a port of Julien Dorra's game;
- the memory card: saving photos, and starting programs from it with a launcher loaded over USB.

Not done yet: anything on the flash (so no start at power-on), reading the battery level.

[AGENTS.md](AGENTS.md) is the working document: the rules we follow, the hardware facts, where everything is and the open
questions. Read it before running anything. [HISTORY.md](HISTORY.md) tells how each result was obtained.

## The camera

| | |
|---|---|
| Processor | AppoTech/Buildwin JT5295 (AX3295B family), OpenRISC, about 144 MHz |
| Memory | 4 MiB RAM, 2 MiB SPI flash |
| Screen | NV3030B, 320 x 240 |
| Keys | seven, on one resistor ladder |
| Also | two image sensors, thermal printer, speaker, microphone, SD card slot, USB |

It is a close relative of two cameras that already have an SDK and a DOOM port, which this work builds on:

- [matu6968/Action_Digital_Kids_Camera_DOOM](https://github.com/matu6968/Action_Digital_Kids_Camera_DOOM): the DOOM port;
- [matu6968/appotech-sdk](https://github.com/matu6968/appotech-sdk): the SDK with its research notes;
- [tbelbek/luxorparts-kdc030d-re](https://github.com/tbelbek/luxorparts-kdc030d-re): USB dump tooling for another JT5295 print camera.

The first two are submodules (two files of the third are copied in `tools/flash-reader/`), along with [matu6968/apxtool](https://github.com/matu6968/apxtool), the USB host library.
Our board, `vision-211646`, lives on a branch of that name in forks of
[the SDK](https://github.com/jonathanperret/appotech-sdk/tree/vision-211646) (which every image builds on) and of
[the DOOM port](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/vision-211646) (which finds the SDK in the folder beside it).

## Layout

| Path | What |
|---|---|
| `tools/` | Host side, Python: USB layer and root broker (`camusb.py`), read-only dump (`camdump.py`), RAM launcher (`ramlaunch.py`), talking to a running image (`apxd.py`), toolchain build script |
| `emu-rs/` | An emulator of the camera, in Rust, that runs the unmodified RAM images: on the command line, or in a web page through WebAssembly |
| `c-programs/preview/` | Live preview from either sensor on the screen (run on the camera) |
| `c-programs/photo-print/` | Prints a photo taken with the camera (run on the camera) |
| `rust-sdk/` | Rust on this CPU: the study, the toolchain build, an example, a demo, the live preview, the four devices together (`devices/`) and Pocket Dimensional 1000 (`pd1000/`), all run on the camera except the first example; and Sunday Drive (`drive/`, run in the emulator only) |
| `sdboot/` | Starting programs from the memory card (the launcher has run on the camera, from RAM) |
| `c-programs/irqtests/`, `c-programs/cputests/` | Measuring the processor: interrupts (run on the camera), instructions and memory (run in the emulator only) |
| `appotech-sdk/` | The SDK (submodule), with our board `vision-211646` |
| `re/` | Scripts and notes for analysing the stock firmware. The disassemblies are generated from your own dump |
| `doom/music/` | A small FM synthesiser and the generator of its tables |
| `doom/e1maps/` | Scripts that build one data file per map of episode 1 and measure them |
| `logs/` | Records of the first screen tests |

## Getting started

You need macOS (the tools have only been used there), Python 3 with `pyusb`, and Homebrew packages for the
toolchain (gmp, mpfr, libmpc, isl, texinfo, meson, ninja).

```sh
git clone --recurse-submodules https://github.com/jonathanperret/vision-print-cam
uv venv .venv && uv pip install --python .venv/bin/python pyusb pyelftools
```

**The stock firmware.** `dumps/stock-flash.bin` is this camera's 2 MiB flash as read over USB (see
[dumps/README.md](dumps/README.md)). `tools/camdump.py` reads your own camera's flash and BootROM into
`~/Backups/print-camera-211646/dump-<time>/` (the published BootROM image is in `apxtool/research/`). `re/prepare.py` regenerates the
disassembly from it.

**Toolchain.** `tools/build-toolchain.sh` builds the `or1k-appotech-elf` compiler. It expects the pinned GCC
and binutils sources in `compilers/`, as described in the DOOM project's `docs/TOOLCHAIN.md`, and installs into
`appotech-sdk/toolchain/install`. Initialise TinyUSB inside the SDK: `git -C appotech-sdk submodule update --init third_party/tinyusb`.

**DOOM.** Generate the music data, build, and launch:

```sh
python3 doom/music/gen_tables.py doom/music/shareware/doom1.wad doom/music
cp doom/music/music_data.inc Action_Digital_Kids_Camera_DOOM/firmware/port/
PATH=$PWD/.venv/bin:$PATH make -C Action_Digital_Kids_Camera_DOOM/firmware BOARD=vision-211646
sudo .venv/bin/python tools/camusb.py          # the USB broker, in its own terminal
.venv/bin/python tools/ramlaunch.py Action_Digital_Kids_Camera_DOOM/firmware/build/vision-211646/doom.manifest.json \
    --data Action_Digital_Kids_Camera_DOOM/wad/doom1_e1m1.wad
```

The same `make` also produces `DOOM.APX`, one file with the game data included (downloaded by the build), for the card launcher: see
[sdboot/README.md](sdboot/README.md). Every other program's `make` produces its `.APX` file too.

The camera must be plugged in with a FAT32 memory card in it; without a card it only appears as a webcam.

**Emulator.** In Rust, native and in a browser: [try it](https://code.jonathanperret.net/vision-print-cam/), or
`cd emu-rs && cargo build --release -p vpcemu-rs`, then `target/release/vpcemu-rs doom --shot 5:title.png`. When an image drives the
printer, the emulator draws the printed paper. See [emu-rs/README.md](emu-rs/README.md). (The first emulator, in C, was retired on
2026-12-21; it is in the Git history.)

## Cautions

- This camera has a print head and a paper motor. A wrong pin can energise them. Do not run images built for
  the other two cameras on it, and read the rules at the top of [AGENTS.md](AGENTS.md).
- Everything here was done on one camera, bought in 2026. Another batch may differ.

## Licences

- Our own code and notes: MIT, see [LICENSE](LICENSE).
- The DOOM port in the submodule is GPL v2, our changes there too; so is its built image in `doom/image/`.
- `emu-rs/web/camera.png` is a picture from Julien Dorra's Pocket Dimensional 1000 mock-up, not covered by our licence.
- `doom/music/shareware/doom1.wad` is id Software's shareware DOOM data, included unmodified; `doom/image/DOOM.APX` contains a converted part of it. Neither is covered
  by either licence. See the notice beside it.
- The small configuration tables copied from the stock firmware (screen initialisation, for instance) are
  facts about the hardware, published as the upstream projects publish theirs.
