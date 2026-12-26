# Feedback on `docs/hardware`: can a newcomer get "hello world" running from it?

Test made on 2026-12-26 at commit `783836e`. Written for a session that will work on the documentation; the testing session changed no documentation. Its test programs are not in the repository.

## The test

- Read `docs/hardware/` and `emu/README.md` only. No source code, no SDK.
- Built the emulator, wrote a program in assembly, assembled it with Ubuntu's `binutils-or1k-elf` 2.42.
- Limit: `AGENTS.md` was loaded in the session automatically. No fact from it alone is believed to have been used.

## Result

It worked on the first run: `hello world` on the UART, and "HELLO WORLD" drawn on the screen with single bytes through `0xa858`.
The program: watchdog stopped, caches reset, PA9 low, timer 0, PLL1 to 144 MHz, UART on PA7, screen pins, controller and panel, pixels, backlight.

Run with:

    vpcemu --ram 02000000:code.bin --ram 02001000:data.bin --entry 02000000 --cache-contents

## Requirements from the owner

1. **The reference shouldn't refer to any existing program.** It has to stand on its own.
2. **Stock firmware references are only relevant as research.** They do not belong in the reference.
3. **The reference must not assume anything about what is in the flash.** For example, it shouldn't tell a programmer to call some existing routine.
4. The one exception is the BootROM, which cannot change. Its routines are documented **on their own**, not as an alternative to the true hardware specification: the hardware must be fully described without them.
5. **Nothing in `re/` may be required reading** to write correct code for the hardware. At most it is referred to in footnotes.

### Links into `re/`

113 links in 26 pages, many in running text or as the source column of a table. Sources move to footnotes, and whatever a developer needs from a note is written into the page.

- The tests below were written without opening anything in `re/`, and what worked did not need it. The notes were not read, so which links hide a needed fact is not known: check each.
- Places to check first, where the text hands the reader on: `soc/usb.md` (`usb-musb.md` for how the registers behave), `camera/sensors.md` (`camera-controls.md`, `sensor/notes.md`), `soc/boot.md` (`listing.txt`, the hidden KiB), `soc/cpu.md` and `soc/interrupts.md` ("its source is"), `camera/keys.md` (`keys/README.md`).
- Seen on the way, not tried: `soc/usb.md`, "Start", says "`0x9840` in five steps" without the values, so the page is not enough on its own to bring USB up.

### Our programs, tools and drivers

- 184 Markdown links into `rust-sdk/`, `tools/` or `emu/`; 26 pages link into `rust-sdk/` or `tools/`.
- Program functions named as the answer: `camera/keys.md` (`apx::multikeys`), `camera/printer.md` (`printhead::cold_setup`), `soc/memory-map.md` (`jt5295::spr`, `apx::load_internal_code!`, the RAM layout "for our programs").
- "Our programs / our drivers" serves as evidence (letter M, defined in `README.md`). "Measured" can stay, without naming the program.

### Stock firmware

181 mentions of "stock" in 30 pages, and 174 addresses of the form `0x020xxxxx`. As sources they are research and go to `re/`. Where the text uses the firmware to *explain what to do* ("as the stock firmware does", "as `0x0204a9dc` does"), the steps have to be written out.

### Things that only work with the stock flash

These are not just citations: a developer with an empty or different flash is stuck.

| Where | Depends on | What the reference needs instead |
|---|---|---|
| `soc/boot.md`, `soc/memory-map.md` | the stock bootstrap to start the RAM chip ("any program in the flash can keep it") | how to start the RAM chip from registers (`0xf800`...). The most serious gap. The ROM's RAM routine (`0x103d94`, registers `0x98c0`...) is no help: `bootrom.md` says it is for another RAM chip, "not this camera's". `registers.md`, "RAM chip controller", gives no values or order for `0xf800`-`0xf8ac` and says "a program never needs these", which is false for a flash without the stock bootstrap. `boot.md`, "Routines of the ROM", lists the routine without saying it does not apply. Until that set-up is documented, a program on such a flash has only the 20 KiB of on-chip RAM (`soc/memory-map.md`) |
| `camera/power.md`, battery; `soc/memory-map.md` | the word the bootstrap leaves at `0x1fec` | the factory word it comes from (`soc/clocks-power.md`, "Factory words", already has the formula) and how to read it |
| `camera/screen.md` | the panel set-up table at flash `0x7e884` (or lcd.rs) | the commands written out |
| `camera/sensors.md` | the 349 register pairs at flash `0x7f6bc` (or stock_tables.rs) | the pairs written out |
| `soc/audio.md` | filter coefficients at `0x0206a32c` | the 27 values |
| `soc/spi-flash.md` | `set_up` of flash.rs | the fixed values |
| `camera/flash.md` | the whole page describes the stock contents | move to `re/`, keeping what is about the chip |
| `soc/boot.md`, `soc/cpu.md`, `soc/memory-map.md` | state, vectors and RAM layout left by the bootstrap or the stock firmware | keep what the hardware and BootROM guarantee; the rest is research |

Writing out the tables means publishing data taken from the firmware: the owner's decision.

## Gaps found, most useful first

1. **Building for a little-endian CPU** (`soc/cpu.md`, or a new short page). The reference says the CPU is little endian and to assemble with `.nodelay`, but not with what.
   Stock GNU `as` 2.42 writes big-endian instructions only: it rejects `-EL`, `--little-endian` and `-mlittle-endian` and has no `.little`.
   What worked: `or1k-elf-ld -Ttext=0x02000000 --section-start=.rodata=0x02001000`, then `objcopy -O binary -j .text --reverse-bytes=4` for the code and `objcopy -O binary -j .rodata` for the data.
   Data left in `.text` would be swapped too. The project's own `binutils-gdb` fork may do better; not checked.
2. **Loading a first program** (`soc/overview.md`, "What a program needs"). The reference says nothing of the program file that the emulator and `ramlaunch.py` take.
   The test avoided it with `--ram` and `--entry`, found in `emu/README.md`. No way to run a raw binary on the camera was found in the reference.
3. **Panel set-up table** (`camera/screen.md`). Of the 31 commands only some are given; the rest are "copied in lcd.rs" and in the flash at `0x7e884`.
   The emulator needs none of them. Whether a real panel shows a picture without them is not known: the page could say so, or give the table.
4. **Pixel byte order** (`camera/screen.md`, `soc/display.md`, "Single bytes"). High byte first is stated for `2a`/`2b`, not for pixel data after `2c`.
   Assumed high first; the emulator showed the intended colour (which is not evidence about the camera).
5. **Screen pins** (`soc/display.md`, "Set-up"). It says "the pins (board.md)", and `board.md` says "the screen's", without the register steps.
   Which pins go to the block (`0x8100` set: taken to be PC5-12, PE1, PE4) and which the program drives (PE2, PE3) had to be put together from `gpio.md`, `board.md` and `display.md`.
   A short list in `display.md` would do. The reading was not tested: the emulator treats pin routing as plain storage.

Smaller, not needed by the test: `display.md`'s set-up says "filter words" without giving them or saying whether they can be left out, and "the unused ones 0" without naming them.

## What the run does not show

- The emulator does not check much of the set-up: see "Emulator limits to fix".
- Nothing was run on the camera. The UART line would need a wire on the LED's pin, PA7.

## Second round: more peripherals, same rules

Small assembly programs, each written from one or two pages of the reference.

Worked as written (in the emulator):

- Timer 1 interrupt at 100 Hz; all the keys tried (UP, DOWN, PRINT, POWER) on the ADC.
- Flash identity and reading, byte by byte and by DMA.
- SD card: set-up, identification, one sector read.
- Compositor: NV21 picture, one overlay with a palette, the order-4 turn; rotation engine; run packer.
- Sound output (a 440 Hz tone came out right); watchdog expiry.
- Card boot with a `BLDR` header built from `boot.md`.

Gaps found:

1. **Flash boot fails with `boot.md` alone** (`soc/boot.md`, "The header"). The table leaves out byte `0x39` (read mode, stock `08`) and bytes `0x3c`-`0x3f` (flash commands, `0f c0 13 03`; `0x3f` is the read command).
   With zeros there the ROM sends command `00` and runs `ff`. Both can be worked out from `bootrom.md` ("Variables", "Header", "Flash"), but only by matching offsets of variables to header fields.
2. **RAM chip for a program booted from flash or card** (`soc/boot.md`, `soc/memory-map.md`). The stock bootstrap starts the RAM chip; a newcomer's header that loads straight to `0x02000000` skips it.
   The reference gives no way to start the chip other than keeping the bootstrap, which breaks requirement 3: it has to describe the hardware. The emulator ran such images, which the camera presumably would not.
3. **Printer, side of the paper** (`camera/printer.md`). Which edge dot 0 lands on is not said. Text drawn with dot 0 as the left came out mirrored in the emulator.
   Also missing: the shift register's clock edge (rising was assumed), a figure for "Wait as the stock does" after PB6 (100 ms was assumed), and a reminder that PA7 must be taken back from the UART.
4. **Overlay registers** (`soc/display.md`). The encoding of size and place is not stated; assumed `(h-1)<<16|(w-1)` and `y<<16|x`, which worked.
5. **Power-on order** (`camera/power.md`, "Turning on"). Opening gate 17 and setting `0x88e0` are listed after the writes that need the bus.
6. **Sound filter** (`soc/audio.md`). The 27 coefficients are not given, only their address in the stock firmware. The test sent zeros.

Not tried: exceptions, tearing line, sensors and capture, JPEG, microphone, I2C, USB, pin interrupts, turning off.

## Emulator limits to fix

Each lets a wrong program pass, or stops a right one. The owner's rule: reference and emulator are updated together, and what cannot be modelled is said in `emu/README.md`.

Met in the tests:

1. **Memory copy channels (`0x8900`) are not modelled for RAM programs.** A program written from `soc/copy.md` waits for bit 1 of `0x8900` forever. The log says "unmodelled SPR"; the README mentions the channels only for stock mode.
2. **UART text appears with no pin routed** (selector 2 = 0), so a missing pin set-up is not noticed.
3. **Pin routing, pin direction for peripherals and clock gates are only stored** (stated in the README). The screen, card, flash and UART set-ups of these tests are therefore unchecked.
4. **The panel works with no set-up table**, and the SPI flash without the "fixed values" of its set-up.
5. **A program loaded from flash or card into the RAM chip runs although nothing started the chip.**
6. **Sound plays with all filter coefficients zero.**
7. **With `--ram`/`--entry`, the clock read 0 and the word at `0x1fec` read 0**, though the README says a launch finds a set clock and 800. Not determined whether a raw start is not a "launch" or the test read them wrongly. If the former, say so or make them alike.

Stated in `emu/README.md`, not exercised here, but of the same kind:

- On-chip RAM is 64 KiB against 20 KiB on the camera.
- A load from nowhere or an unaligned jump raises an exception where the camera stops; the overflow bit is not modelled.
- Parts of the compositor are logged and left out (scaler, gamma, matrix, order 6).

README statements that look out of date: "Stubbed: SD card not modelled" (`--sd` works) and "No interrupts in RAM launches" (they work, with no option needed).

## What was good

The "What a program needs" list, the state at start (`soc/boot.md`), the clock-change code and cache sequence given as assembly, and the UART page could be used as written.
