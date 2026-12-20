# vpcemu: emulator for the Vision Print Camera 211646

Runs our RAM images for the camera (AppoTech JT5295) unmodified on the Mac and shows the screen in a window.
Nothing here talks to USB or to the real camera. State on 2026-12-20: the first-light payload and the DOOM build both run;
DOOM boots to the title screen, the menu works and E1M1 plays (checked with headless screenshots, see `shots/`).

## Build

    make -C emu          # needs a C compiler and zlib; uses SDL2 (Homebrew sdl2-compat, found through pkg-config) for the window

Without SDL2 the build is headless only.

## Run

    emu/vpcemu doom                      # the window: build/vision-211646/doom.manifest.json + wad/doom1_e1m1.wad
    emu/vpcemu doom --mute               # same, no sound
    emu/vpcemu doom --headless --seconds 12 --shot 3.5:/tmp/title.png \
        --key 4:PRINT:0.2 --key 5:SHUTTER:0.2 --key 6:SHUTTER:0.2 --key 7:SHUTTER:0.2 --shot 10:/tmp/e1m1.png --wav /tmp/doom.wav
    python3 emu/tools/run_lcdprobe.py --after 20     # the first-light payload, screenshot in emu/shots/lcdprobe.png (--window keeps it up)

`vpcemu` with no arguments lists the options (`--shot-every S:PREFIX`, `--scale N`, `--manifest`, `--wad`, `--no-wad`, `--flash`,
`--no-flash`, `--ram-zero`, `-v`, `-vv`). Times are emulated seconds since the image's entry. The UART console of the image
(its boot trail, the engine's log, the `stats:` line every 5 s) is printed on stderr as `[uart ...]`.

### Keys in the window

| Keyboard | Camera key | In the game | In a menu |
|---|---|---|---|
| Up, W | UP | forward | up |
| Down, S | DOWN | backward | down |
| Left, A | BACK | turn left | back |
| Right, D | M | turn right | enter |
| Space, Ctrl | SHUTTER | fire | enter |
| Return, E | PRINT | use / open | value - |
| Esc, P, Tab | POWER | tap: next weapon; hold 0.65 s: menu; hold 3 s: power off (the emulator stops) | |
| F12 | | screenshot into `emu/shots/` | |
| Cmd-Q, closing the window | | quit | |

On the title screen any key opens the menu. All seven keys are one resistor ladder, so one key at a time: the key pressed last wins
(what the real ladder reads with two keys down is unknown). In headless mode `--key T:NAME:D` presses a key by its camera name.

## What is modelled, and where each fact comes from

- **CPU** (`src/cpu.c`): OpenRISC ORBIS32, little endian, no delay slots, `l.jal`/`l.jalr` link PC+4 (docs/TOOLCHAIN.md and
  SOC_IDENTIFICATION.md of the reference project; the BootROM disassembly has no slot instructions either). All instructions that occur in
  `doom.disasm` and `lcdprobe.disasm`, plus `l.cmov`, `l.ff1`, `l.ext*`, `l.rfe`, `l.addc`. An unknown instruction is logged with its PC and
  raises the illegal-instruction exception.
- **Exceptions**: the SDK's layout (sdk/src/exception.c): 16-byte slots at address = vector number (0x20 bus error, 0x70 illegal
  instruction), EPCR/EEAR/ESR in SPRs 0x20/0x30/0x40. A fault with no handler installed stops the emulator. **No interrupts**: the SDK
  is polled throughout and keeps the interrupt mask (SPR 0x4800) closed, so none are delivered.
- **Memory**: DDR 0x02000000 + 4 MiB; on-chip RAM 0..0xffff (includes the exception slots, the crash record at 0x3400 and the USB
  packet RAM at 0x8000); BootROM 0x100000 + 64 KiB from `dumps/bootrom.bin`, readable but not executed. Anything else is a bus error.
- **Launch state** (`load_doom` in `src/main.c`, after tools/doomlaunch.py): reservation windows zeroed, segments, WAD at 0x02000000,
  footer at 0x0217fff0; entry with r3 = 0x02000000 and r9 = 0x102564 as the BootROM's 0xCB helper at 0x102530 does (read from the
  BootROM), r1 just below the loader's stack 0x4f6c. Registers start with the values `tools/lcdprobe.py` read from the real camera in
  loader mode (logs/lcdprobe-20261220-165202.json, "before"), the PM chip likewise, plus the 96 MHz PLL pair and timer set-up that
  sdk/src/clock.c insists on. RAM outside the windows is filled with pseudo-random bytes (on the camera it holds old data).
- **Time**: one cycle per instruction, three more for a taken branch or jump. That reproduces both figures research/clock.md gives for
  the SDK's calibration loop (2390 ticks at 96 MHz, 1593 at 144 MHz) exactly. The CPU frequency follows the PLL1 coefficient
  (SPR 0x885c / 2). SPR 0x9804 is the 14-bit 32768 Hz counter. The DOOM image reports 35.0 frames per second, as on the camera.
- **Screen** (`src/panel.c`, LCD part of `src/soc.c`): bytes through SPR 0xa858 with the command/data line on PE2; frames through the
  compositor (NV21 planes at c828/c830, pitch c82c, size c810, trigger a800 bit 1, completion a804 bit 3 and c80c bit 0) converted with
  full-range BT.601 to RGB565 and fed to the panel as data bytes. Panel: 2a/2b/2c/3c, 36 (MX, MY, MV, BGR), 20/21, 3a (16 and 18 bit),
  10/11, 28/29, 01, the reset line (SPR 0x8874 bit 8) and the backlight (PM register 0x54 bit 6): the picture is black unless the panel
  is awake, on and lit. Other commands are accepted and ignored. The view is the owner's: panel origin top right, 240 axis down, 320 axis
  right to left.
- **Keys**: ADC channel 3 returns the values a running image read on the camera (6, 131, 240, 514, 705, 788, 916; idle 1023).
- **PM chip** (SPRs 0x88e0/0x88ec), **watchdog** (0x880c; a write of 0x39 stops the emulator as a reset), **UART** transmit,
  **SPI flash** (JEDEC 5e4015, read, status; `dumps/stock-flash.bin` read-only, program and erase only change a copy in memory),
  **audio DAC** (blocks by DMA with the one-deep queue of sdk/src/audio.c; samples go to the window's sound and to `--wav`).

## Stubbed

- **USB**: the core reads as "no host": no bus reset, no interrupts; the PHY reports ready. The APXD debug protocol is not available.
- **SD card**: not modelled. Its registers (0x9280, 0x9880..) are stored and logged as unmodelled; the image reports "SD: NOT READY",
  which only matters with `--no-wad`.
- GPIO, pin mux, clock gates, cache control, compositor coefficients, codec registers: plain storage. `-vv` logs the first access to each.
- Battery ADC channels 9 and 11 return 500 and 246 (the DOOM image does not use them).
- Printer, sensors, microphone, JPEG: nothing.

Any access to a register outside these lists is logged once per register with the PC (`read of unmodelled SPR ...`) and behaves as
storage; an unread register reads 0.

## Unverified

- Instruction timing beyond the calibration loop (loads, stores, `l.mul` 3 cycles, `l.div` 5 cycles are guesses), so code that is
  memory-bound may run faster here than on the camera. The frame rate only matches because the game is limited to 35 tics per second.
- Duration of a frame transfer (1.6 LCD clocks per byte, fitted to one figure for another board: about 19 ms per frame here).
- The YUV to RGB arithmetic of the compositor (standard full-range BT.601, chroma not interpolated); colours may differ slightly.
- MADCTL handling is the ST7789 convention; only 0x00 and 0xa0 are confirmed by what the owner saw on the real screen.
- Panel state at launch: the emulator starts with an awake, unlit, empty panel; what the stock firmware leaves is not known.
- On-chip RAM size, the loader's exact stack pointer and r4/r5 at entry, SPR 0x18's initial value (0 here).
- Unaligned accesses are performed and logged; whether the chip traps is unknown. The watchdog never expires here.
- Sound was only checked as numbers (16 kHz, non-silent from 0.93 s, 22 s of samples for 22 s of run), not by ear. Volume and the
  amplifier are not applied.
- The window was started with the real video driver for 6 s (it kept real time and closed cleanly) and its code path was run with SDL's
  dummy driver; nobody has looked at it or typed into it yet. Keyboard input reaches the image through the same ladder value as `--key`.

## Files

`src/cpu.c` interpreter, `src/soc.c` registers and peripherals, `src/panel.c` panel, `src/main.c` command line, launch, window,
loader pipe, `src/png.c` screenshots, `tools/run_lcdprobe.py` host side of the first-light payload (it loads `tools/lcdprobe.py` with a
stand-in for its USB module and calls its own functions), `shots/` reference screenshots.
