# History

How the results of this project were obtained: what was tried, on which day, with which build, and what was measured. **Nothing here is an instruction**: commands, paths and
file names are those of the day, and many no longer exist. To use or build anything, start from the [top README](../../README.md); the rules and facts in force
are in [AGENTS.md](../../AGENTS.md), and the hardware is described in [docs/hardware](../hardware/README.md).

| File | What |
|---|---|
| [HISTORY.md](HISTORY.md) | The whole project up to 2026-12-23 |
| [AGENTS-2026-12-26.md](AGENTS-2026-12-26.md) | AGENTS.md with its dates and builds: which program ran on the camera, and when |
| [rust/REPORT.md](rust/REPORT.md), [NOTES.md](rust/NOTES.md), [PURE-RUST.md](rust/PURE-RUST.md) | The study of Rust on this processor (2026-12-20), and of doing without C |
| [camera-origin.md](camera-origin.md) | Which model the camera is, and who sells it |
| [nv21-letters.png](nv21-letters.png) | Letters on the camera's screen, sent as NV21 (2026-12-31): the horizontal strokes of the first line, on an odd row, are pale |
| [camera-tests.md](camera-tests.md) | The tests run on the camera, and their results |
| [emu.md](emu.md) | The emulator: its origin, and the comparisons with the C one |
| [camera-app.md](camera-app.md), [launcher.md](launcher.md), [devices.md](devices.md), [demo.md](demo.md), [bracket.md](bracket.md), [compositor.md](compositor.md), [keymeasure.md](keymeasure.md) | Programs: runs on the camera and measurements |
| [doom.md](doom.md), [drive.md](drive.md), [windup.md](windup.md), [pagaille.md](pagaille.md), [pd1000.md](pd1000.md) | Games: the same |
| [panorama.md](panorama.md) | Panorama: the comparison with the C, and what the emulator measured |
| [face-remix.md](face-remix.md) | Printer Cam Face Remix: the same |

The analysis of the hardware and of the stock firmware is in `re/`, with its own dates.

Built programs were kept in Git until 2026-12-26: `rust-sdk/*/build/NAME.elf`, `doom/image/doom.elf` (build `b2d5c60cac447adf`) and `doom.wad`, last in commit `783836e`.

A new entry goes in the file named after the folder it is about, with its date and build number.

## From the top README and AGENTS.md

Our programs were built on the SDK, in C, until 2026-12-24; Rust drivers written from it, several of them ports of its files, and from this camera's own firmware took its place (`rust-sdk/jt5295/`), and its research
notes were in `re/soc/` until 2026-12-29. Two files of the third are copied in `tools/flash-reader/`, and [matu6968/apxtool](https://github.com/matu6968/apxtool), a USB host library, is a submodule.
Our board, `vision-211646`, lives on a branch of that name in forks of
[the SDK](https://github.com/jonathanperret/appotech-sdk/tree/vision-211646) (no longer used) and of
[the DOOM port](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/doom1-wad) (there now branch `doom1-wad`, whose history has the earlier ones: the game in C, on our Rust drivers; not a submodule: `doom/image/` holds the built image and rebuilds it).

(The first emulator, in C, was retired on
2026-12-21; it is in the Git history.)

| Path | What |
|---|---|
| (removed) | The C SDK (`appotech-sdk`), `apx-sys` and the Makefiles: replaced by Rust on 2026-12-24; the last commit with them has the tag `c-sdk-last`. Our C programs, in Git only: `c-programs/irqtests/` and `cputests/` (interrupt and CPU tests) up to commit `66027d4`; `preview/` and `photo-print/` (`printer5` until 2026-12-23; sensors and printer) up to `c1ff899`; `printer1` to `printer4` and `sensorid` up to `686abc0`. Notes and results in `re/` |

## Where `README.md` spoke of the C SDK

The lines as they were until 2026-12-26:

- It is a close relative of two cameras that already have an SDK and a DOOM port, which this work began from:
- [matu6968/appotech-sdk](https://github.com/matu6968/appotech-sdk): the SDK with its research notes;
- Our programs are in Rust, on drivers of our own (`rust-sdk/jt5295/`); what the SDK's author found out about the chip is in [their notes](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/README.md). Two files of the third are copied in

## Where `AGENTS.md` spoke of the C SDK

The lines as they were until 2026-12-26:

- Submodule: `apxtool` (unmodified, for the Python host tools). The C SDK was one until 2026-12-24; nothing uses it any more. Its notes were copied in `re/soc/` until 2026-12-29: every one is in [the author's repository](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/README.md), where links now go. Our copy had eight lines changed (dead links; a remark on which flash chips the SDK of our fork accepted).
- **The stock firmware is the reference** for how a peripheral is driven; the C SDK our drivers were first written from was reverse engineered, and partly made up (owner, 2026-12-24).
- Programs are **stripped ELF files, `build/NAME.elf`** (since 2026-12-24; before, `.APX`), made from the linker's output by

## The `apxtool` submodule

Until 2026-12-26, [matu6968/apxtool](https://github.com/matu6968/apxtool) was a submodule in `apxtool/`, at commit `ae9d505`. The Python host tools used three of its files,
now copied in `tools/apxtool/`, and its BootROM image, the same file as `dumps/bootrom.bin`. Paths in `apxtool/` in older notes (`re/soc/` too) are those of that repository.
