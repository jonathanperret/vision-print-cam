# Reference check: can the hardware reference be programmed from?

Scope: `docs/hardware/` and `emu/README.md` only; the emulator was built and run (`emu/target/release/vpcemu`).
Assembler: `binutils-or1k-elf` 2.42 from apt (the package the reference names). Every program here is written from the reference alone.
Time budget: 15 minutes, of which most went to the screen (item 1).

## Items

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | A picture drawn by us, screenshot | **Not achieved.** The screen stays black in every variant tried | `tests/screen/screen.png`, `screen-turned.png` (both black, 3 s run) |
| 2 | Timer interrupt with our handler | not attempted (time) | |
| 3 | File written to and read back from the card | not attempted (time) | |
| 4 | Program started from a flash image through the BootROM | not attempted (time) | |
| 5 | Sound, sensor, JPEG, printing | not attempted (time) | |

### Item 1 in detail: what was seen

Program: `tests/screen/screen.S` (built to `screen.bin`, run with `vpcemu --ram 2000000:screen.bin --entry 2000000`).
It sets the stack, clears the interrupt bits, feeds the watchdog, fills a 320x240 NV21 picture in PSRAM (three bands), then
does, in order: the panel reset line (high 50 ms, low 100 ms, high 50 ms), the maker's panel commands, sleep out, 3a, 20, on,
the window commands and write memory (0x2c) with PE2 high, the compositor frame of `display.md` steps 3 to 10, the scaler
filter words, and the PMIC backlight (register 0x54 bit 6, read-modify-write). The frame is repeated in a loop.

Observed in the emulator (screen output and log, not inferred):
- The panel receives the frame: 76,800 panel pixels per frame, 139 DMA frames in 3 s, 18 to 1,927 PIO bytes.
- The backlight write goes out as the reference describes (`0x88e0` select bit 0x140, command `0x55`, value `0x61`).
- The log says `panel: hardware reset`, and `panel: switched on (29) after a reset with none of the maker's set-up commands` before the maker's set-up was added; after adding it, the commands are "accepted and ignored (vendor set-up)".
- The screen is still black.
- The emulator's own demo (`images/demo.elf`) shows its picture in the same run conditions. The demo writes the same PMIC sequence and the reset-line writes (`0x886c`, `0x8874`), so the difference is in my program, not in the emulator's screen path.

Variants tried, all black:
1. Without the reset line, without the maker's set-up, without the scaler filter words.
2. With the reset line (as in the reference), the maker's set-up commands, and the scaler filter words (40 words from `0xc880`).
3. Repeated frames (153 DMA frames in 3 s, to rule out a single-frame race): still black.
4. Panel order `0x36 = 00` with the turned planes and the `c818 = 0x52481` values of `display.md` "A landscape picture in the panel's order": still black.

Not done, and the first suspect for the next attempt: the pin set-up of `camera/screen.md` "Set-up" step 2 (pin mux `0x8348` bits 9:6 = 13, PC5-12, PE1, PE2, PE4 routed in `0x8380`/`0x8040`/`0x8100`) and the clock-gate step (clear bits 25 and 7 of `0x8840`). The reference says the screen works "after exactly this" (M), and I skipped both, relying on the RAM launch's state. The emulator's own note says a frame "still takes its time" without the pins, which says they matter to the emulator. Not yet tested.

## Where the reference is incomplete, wrong or misleading (so far)

Each entry says whether I saw it in output (**seen**) or infer it from reading (**inferred**).

1. **`camera/screen.md` "Set-up" step 2 and `soc/display.md` "Set-up" step 2 give the pin set-up as one table, but the bank E mask `0x16` and the bank C mask `1fe0` are not tied to the registers `0x8380`, `0x8040`, `0x8100` in the text.** The reader must work out which register holds bank E's bits. (**inferred** from reading; I did not get to apply it.)
2. **The reset line (`0x886c` / `0x8874`) is described only in `camera/screen.md` "Set-up" step 1, with the field `29:27 = 2` marked as "probably" (F, I).** The emulator's demo writes the same values. The write sequence is clear enough to follow. (**seen**: the demo's trace; not a program output of mine.)
3. **"Set `0x140` in `0x88e0`" (`camera/power.md` bus step 1) also sets bit 6 of `0x88e0`, which the page says is set "once"**; the page does not say the 0x140 write is that once-only set. Working anyway. (**seen** working in the trace.)
4. **The panel's "on" and "out of sleep" are said to be needed (`0x29`, `0x11`) but the log says the panel "switched on (29) after a reset with none of the maker's set-up commands: what the camera's panel shows then is not known".** The reference's "Set-up" table is the maker's set-up; it is not stated whether a camera ever shows a picture without it. (**seen** in the emulator log; the camera is not known.)
5. **The `display.md` frame sequence has no step for the scaler filter's effect at 1 to 1 when the words are zero.** The page says "whether a picture at 1 to 1 comes out right with them left at zero was not tried: write them." I wrote them; still black, so this does not explain the black screen. (**seen**.)
6. **`soc/programs.md`, the program's watchdog value `0x880c = 0x50005`**: it is the reference's own example and works (the `feed` routine). OK, not a problem.
7. **The assembler's constant trap in `programs.md`** (`l.ori` takes 16 bits and silently truncates): the reference warns about it and it is right; my `LI` macro with `hi()`/`lo()` avoids it. Confirmed by the program running. (**seen**.)

## Commands

    cd reference-check/tests/screen
    or1k-elf-as -o screen.o screen.S
    or1k-elf-ld -Ttext=0x02000000 -o screen.elf screen.o
    or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 screen.elf screen.bin
    ../../emu/target/release/vpcemu --ram 2000000:screen.bin --entry 2000000 --seconds 3 --shot 2.9:screen.png
