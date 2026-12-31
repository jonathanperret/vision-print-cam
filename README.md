# Running our own code on the Vision print camera (211646)

The "Vision instant camera en printer" is a kids' camera with a built-in thermal printer, sold by Action
(article 3222538, label "Print Camera, Model No. 211646"). This repository holds the tools and notes used to
run our own programs on it, loaded into RAM over USB: a power cycle then brings the original firmware back.
Our own camera application has also been installed in the flash of two cameras, in place of the original
firmware ([re/flash-replacement.md](re/flash-replacement.md)); running programs from RAM does not need it.

What works on the real camera:

- reading the flash and the BootROM over USB, read-only;
- a first-light test that drives the screen from a 1.7 KB payload;
- DOOM (all nine levels of the shareware episode), with sound effects and FM music, at 35 frames per second;
- live preview from both image sensors, about 12 frames per second, without tearing;
- the thermal printer: paper feed, a test pattern, then a photo taken with the camera and printed;
- programs written in Rust, from the drivers up: a demo, the live preview, an example that uses the sensors, printer, memory card and
  flash (read only) together, and Pocket Dimensional 1000, a port of Julien Dorra's game;
- the memory card: saving photos, and starting programs from it, from the camera application;
- our own camera application, started from the flash at power-on.

Not done yet: putting the original firmware back in the flash of a real camera, reading the battery level.

[AGENTS.md](AGENTS.md) has the rules that bind everyone and, for each kind of work, the file to read ([docs/agents](docs/agents/)): on the camera, on the code, on research. Read it before running anything. How each result was obtained is kept apart, in [docs/history](docs/history/README.md): nothing there is needed to use or build anything.

## The camera

| | |
|---|---|
| Processor | AppoTech/Buildwin JT5295 (AX3295B family), OpenRISC, about 144 MHz |
| Memory | 4 MiB RAM, 2 MiB SPI flash |
| Screen | NV3030B, 320 x 240 |
| Keys | seven, on one resistor ladder |
| Also | two image sensors, thermal printer, speaker, microphone, SD card slot, USB |

**[Hardware reference](docs/hardware/README.md)** ([on the web](https://code.jonathanperret.net/vision-print-cam/hardware/), with a search): the chip, its registers, the camera's parts and pins, and how each fact is known.

It is a close relative of two cameras that others had already explored, which this work began from:

- [matu6968/Action_Digital_Kids_Camera_DOOM](https://github.com/matu6968/Action_Digital_Kids_Camera_DOOM): the DOOM port;
- [matu6968/appotech-sdk](https://github.com/matu6968/appotech-sdk): a C SDK for this chip, and its author's [research notes](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/README.md);
- [tbelbek/luxorparts-kdc030d-re](https://github.com/tbelbek/luxorparts-kdc030d-re): USB dump tooling for another JT5295 print camera.

Our programs are in Rust. Their drivers (`rust-sdk/jt5295/`) were written from matu6968's C SDK and from this camera's own firmware, and several are ports of the
SDK's: [rust-sdk/CREDITS.md](rust-sdk/CREDITS.md) says which. Two files of tbelbek's are copied in
`tools/flash-reader/`, and three of [matu6968/apxtool](https://github.com/matu6968/apxtool), a USB host library, in `tools/apxtool/`. DOOM is built from
[our fork of the port](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/doom1-wad).

## Layout

| Path | What |
|---|---|
| `tools/` | On the computer: `vpc/` builds, checks and runs the programs; `usb/` talks to the camera (RAM launcher, read-only dump, log of a running program); the script that builds the compiler |
| `images/` | The demo, already built, to try the emulator or the camera with |
| `emu/` | An emulator of the camera, in Rust, that runs the unmodified RAM images: on the command line, or in a web page through WebAssembly |
| `rust-sdk/examples/` | **Short programs to start from**, one for each thing the library does: screen, keys, sound, photos, printing, files, webcam (run in the emulator) |
| `rust-sdk/` | The programs in Rust: an example on the drivers alone, a demo, the live preview, the four devices together (`devices/`) and three programs of Julien Dorra's, Pocket Dimensional 1000 (`pd1000/`), Panorama (`panorama/`, overlapping shots joined into one long print) and Face Remix (`face-remix/`, two portraits mixed and printed on one strip), all run on the camera except the first example; Sunday Drive (`drive/`, a driving game in French); Windup Post (`windup/`, a game seen from above); and La Grande Pagaille (`pagaille/`, races in odd vehicles in French) |
| `rust-sdk/kernel/` | What the camera application starts programs from the memory card with, and what brings it back at their end |
| `rust-sdk/jt5295/`, `fat/`, `apx/` | The drivers, the memory card's file systems, and the library the programs are written with |
| `re/` | Scripts and notes for analysing the stock firmware. The disassemblies are generated from your own dump |
| `doom/image/` | DOOM: a Makefile that builds it from our fork of the port |
| `docs/hardware/` | The hardware reference |
| `docs/history/` | How things were found, tried and measured: dated records, not instructions |
| `logs/` | Records of the first screen tests |

## Getting started

You need [rustup](https://rustup.rs), with its usual stable Rust, for the emulator and the tools. The programs need one particular nightly
(`rust-sdk/rust-toolchain.toml`): rustup downloads it by itself the first time (1.5 GB on disk) and uses it in `rust-sdk/` only. A `cargo` that is not
rustup's, such as a Linux distribution's package, does not.

The programs also need our compiler back end, which `cargo vpc setup` downloads: it is published for macOS on Apple Silicon, where it needs
Homebrew's `gmp mpfr libmpc isl zstd`, and for Linux on x86-64 and arm64 ([below](#on-linux)).

```sh
git clone https://github.com/jonathanperret/vision-print-cam && cd vision-print-cam
cargo vpc setup                                           # downloads the compiler
(cd emu && cargo build --release -p vpcemu)               # the emulator
cargo vpc run demo                                        # builds rust-sdk/demo and starts it in the emulator
```

The emulator opens no window: it prints the program's log and ends by itself after ten emulated seconds. To see the screen, have it saved:
`cargo vpc run demo --shot 4:demo.png` writes it as it is at 4 s, and `--seconds N` runs longer ([emu/README.md](emu/README.md) has the other
options). To play with a program, use the [web page](https://code.jonathanperret.net/vision-print-cam/).

A build goes to `build/` in the program's folder, which Git ignores. One program already built, the demo, is in
[images/](images/README.md); the [web page](https://code.jonathanperret.net/vision-print-cam/) has all of them to download ("Programs for the camera").

[tools/vpc](tools/vpc/README.md) has the other commands. In a program's folder, `cargo build` and `cargo run` work too.

### On Linux

`cargo vpc setup` downloads the compiler for x86-64 and arm64 (tried on Ubuntu 24.04, x86-64). It was built on Ubuntu 22.04, so it needs glibc 2.35 or newer, and these libraries:

```sh
sudo apt-get install libgmp10 libmpfr6 libmpc3 libisl23 libzstd1
cargo vpc setup
(cd emu && cargo build --release -p vpcemu)               # the emulator
cargo vpc run demo
```

On another system, or to build it yourself from its sources (tried on Ubuntu 24.04, x86-64), from the repository's folder:

```sh
sudo apt-get update && sudo apt-get install git build-essential perl bison flex texinfo libgmp-dev libmpfr-dev libmpc-dev libisl-dev libzstd-dev
tools/build-toolchain.sh ~/vpc-toolchain                  # any folder outside the repository; 12 minutes with 4 cores
mv ~/vpc-toolchain/out rust-sdk/toolchain                 # where `cargo vpc` looks for it (0.2 GB)
(cd emu && cargo build --release -p vpcemu)               # the emulator
cargo vpc run demo
```

The build takes 6.5 GB in `~/vpc-toolchain` at its peak. It downloads from `github.com` (the sources), `index.crates.io` and `static.crates.io` (Rust
libraries), and `static.rust-lang.org` (the nightly, if rustup does not have it yet).

What is left in `~/vpc-toolchain` (1 GB: logs, sources, an archive of the result) can then be deleted. The emulator alone needs only Rust, not this compiler.

**The stock firmware.** `dumps/stock-flash.bin` is this camera's 2 MiB flash as read over USB (see
[dumps/README.md](dumps/README.md)). `cargo vpc camdump` reads your own camera's flash and BootROM into
`~/Backups/print-camera-211646/dump-<time>/` (the published BootROM image is `dumps/bootrom.bin`). `re/prepare.py` regenerates the
disassembly from it.

**Toolchain.** GNU binutils and a Rust compiler that goes through GCC, with a C library for the one program in C, built from their sources by `tools/build-toolchain.sh` in
[a workflow](.github/workflows/rust-toolchain.yml) for macOS (arm64) and Linux (x86-64, arm64), or by you [on Linux](#on-linux). Those steps are all you need to build.

**DOOM.** The web page has it to download, `doom.elf` and `doom1.wad`. To build it from [our fork of the port](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/doom1-wad), and launch it:

```sh
cargo vpc broker                               # the USB broker (asks for sudo), in its own terminal
make -C doom/image                             # downloads the fork, makes build/doom.elf, puts doom1.wad beside it (doom/image/README.md)
cargo vpc launch doom/image/build/doom.elf
```

The game data, all nine levels of the shareware episode, is id Software's `doom1.wad`: copy it to the folder `APPS` of the camera's memory card.
The program also starts from the card, on
[the camera application's](rust-sdk/camera-app/README.md) Applications page. `cargo vpc build` makes the other programs' `NAME.elf` files.

The camera must be plugged in with a FAT32 memory card in it; without a card it only appears as a webcam.

**Emulator.** In Rust, native and in a browser: [try it](https://code.jonathanperret.net/vision-print-cam/), or
`cd emu && cargo build --release -p vpcemu`, then `target/release/vpcemu ../images/demo.elf --shot 3:demo.png`
(DOOM needs a card: [emu/README.md](emu/README.md)). When an image drives the
printer, the emulator draws the printed paper. See [emu/README.md](emu/README.md).

## Cautions

- This camera has a print head and a paper motor. A wrong pin can energise them. Do not run images built for
  the other two cameras on it, and read [docs/agents/camera.md](docs/agents/camera.md).
- Everything here was done on two cameras, bought in 2026. Another batch may differ.

## Licences

- Our own code and notes: MIT, see [LICENSE](LICENSE).
- What is ported from [matu6968/appotech-sdk](https://github.com/matu6968/appotech-sdk) and the copy of its notes: MIT, Copyright (c) 2026 matu6968, see [rust-sdk/LICENSE-appotech-sdk](rust-sdk/LICENSE-appotech-sdk) and
  [rust-sdk/CREDITS.md](rust-sdk/CREDITS.md), which also has TinyUSB's.
- The DOOM port is GPL v2, our changes to it too; so is the built image on the web page; the README of `doom/image/` points to the source.
- The BootROM in `dumps/`, which the emulator has built in, and the stock flash image there are their makers': see [dumps/README.md](dumps/README.md).
- `emu/web/camera.png` is a picture from Julien Dorra's Pocket Dimensional 1000 mock-up, not covered by our licence.
- `doom1.wad`, on the web page, is id Software's shareware DOOM data, unmodified, and `doom.elf` has its instrument table: covered by neither licence. See the README
  of `doom/image/`.
- The small configuration tables copied from the stock firmware (screen initialisation, for instance) are
  facts about the hardware, published as the upstream projects publish theirs.
