# my-game: paddle game for the camera 211646 (NOT WORKING YET)

## Status
- Builds: `game.S` assembles and links with binutils-or1k-elf (2.42); `code.bin` and `bytes.bin` are produced.
- Screen: the program sets up the panel (the same sequence as the reference's picture program) and lights the backlight.
  The emulator shows the picture's first frame only; a screenshot of it is `screenshot-first-frame.png` (if present).
- **Does not work**: the timer 1 interrupt (line 1, vector 0x50, base 0x02000000 written to 0x0050, bit 14 and bit 1 of 0x0018 set)
  is taken at PC 0x50 instead of the stub at 0x02000050. The emulator then runs the empty on-chip RAM at 0x50 and the
  watchdog resets the chip about 1.8 s after the first tick. Cause not found: the base register may need a different value or
  the stub may need to be on-chip. Not investigated further.
- Keys (ADC channel 3) and the paddle/ball logic are written but **not run**, since the loop never gets past the first tick.
- Best score: kept in RAM only. **Not saved to the memory card** (no card code written).
- Sound: not done.

## Build and run
    or1k-elf-as -o game.o game.S
    or1k-elf-ld -Ttext=0x02000000 --section-start=.bytes=0x02008000 -o game.elf game.o
    or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 game.elf code.bin
    or1k-elf-objcopy -O binary -j .bytes game.elf bytes.bin
    emu/target/release/vpcemu --ram 02000000:code.bin --ram 02008000:bytes.bin --entry 02000000 --seconds 4 --shot 3:screen.png

## Sources
Only `docs/hardware/` and `emu/README.md` were read for the design (screen, keys, ADC, timers, interrupts, programs).
