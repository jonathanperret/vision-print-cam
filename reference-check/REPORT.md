# Reference check: can the hardware reference be programmed from?

Scope: `docs/hardware/` and `emu/README.md` only. The emulator was built (`emu/`, `cargo build --release -p vpcemu`) and run.
Assembler: `binutils-or1k-elf` 2.42 from apt, the package the reference names. All programs were written from the reference alone.
Time: about 12 of the 15 minutes. Item 3 and item 5 were not attempted.

## Results per item

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Picture we drew, shown in a screenshot | **Not achieved.** The panel gets the frame but shows black | `tests/screen/screen.png`, `screen-turned.png` |
| 2 | Timer interrupt with our handler that changes state | **Achieved in substitute form.** The handler counts; it does not change the screen (item 1 failed) | `tests/timer-irq/irq.S`; `count.bin` = `000007d2` (2002) after 1 emulated second |
| 3 | File written to the memory card and read back | not attempted (time) | |
| 4 | Program started from a flash image through the BootROM | **Not achieved.** The BootROM does not start the flash image: it sends flash commands the reference does not list, then falls through to the USB loader | `tests/flash-boot/boot.S`, `flash.img`, `marker.bin` (`00 00 00 00`, no marker) |
| 5 | Sound, sensor, JPEG or printing | not attempted (time) | |

## Item 1: what was seen and what was tried

Program: `tests/screen/screen.S`. Run: `vpcemu --ram 2000000:screen.bin --entry 2000000 --seconds 3 --shot 2.9:screen.png`.
It sets the stack, feeds the watchdog, fills an NV21 picture (320x240, three bands) in PSRAM, then follows `camera/screen.md` and `soc/display.md`:
clock gates (`0x8840` bits 25 and 7), pin mux and pins for PC5-12 and PE1, PE2, PE4 (bank offsets from `gpio.md`), the reset line,
the maker's set-up commands, sleep out, `3a`, `20`, `29`, the window, write memory with PE2 high, the compositor frame of
`display.md` steps 3 to 10 with the scaler filter words, then the PMIC backlight (`0x54` bit 6). The frame repeats in a loop.

Seen (log and counters, not inferred):
- 76,800 panel pixels per frame; DMA frames and PIO bytes go out (e.g. 139 frames and 1,927 bytes in 3 s).
- The log: `panel: hardware reset`; `switched on (29) after a reset with none of the maker's set-up commands` before the set-up was added; then `accepted and ignored (vendor set-up)`.
- The luma buffer holds the intended values at the end of the run (`--dump`), so the source data is right.
- The backlight write is the one `camera/power.md` gives (select, `0x55`, `0x61`). The emulator's demo writes the same PMIC sequence and shows its picture in the same run.
- The screen is still black in every variant: (a) no reset, no set-up, no filter; (b) reset, maker's set-up, filter words; (c) 153 repeated frames; (d) panel order `0x36 = 00` with the turned planes and `c818 = 0x52481` (`screen-turned.S`); (e) with the pin and clock-gate set-up of step 1 and 2 of `camera/screen.md`.

Inferred, not tested: the first suspect is something the screen needs and the reference states only in prose or not at all. The reference says the "Set-up" for a picture was tried on a camera only for the set-up as a whole.

## Item 2: what was seen

`tests/timer-irq/irq.S`: timer 1 (control `0x9810`, period `0x9818` = `bb7f`, status `0x98ac`), line 1 in `0x4800`/`0x4804`,
the stub at `0x50` (an `l.j` to the handler, written by the program), `0x0050` = 0, bit 14 and bit 1 of `0x0018`. The handler acknowledges
timer 1 with bit 5 of `0x98ac`, adds one to a counter in PSRAM and returns with `l.rfe`.
The count after one emulated second is 2002, which is the expected 2000 for a 0.5 ms period at 96 MHz.
The clock gate for timer 1 is bit 11 of `0x8840` (`clocks-power.md`: timers 0 to 3 at bits 10 to 13); clearing it was needed for nothing observed, since the emulator counts regardless.

## Item 4: what was seen

Image: `tests/flash-boot/flash.img` (2 MiB; header per `soc/boot.md` "The header": `BLDR`, flags `04`, load and entry `0x1000`, one sector at sector 1, `0x039` = `08`).
Run: `vpcemu --flash flash.img --seconds 2`, no program. Seen in the log: `BootROM: start-up source 5, the flash`, then
`SPI flash command ff is not modelled` and `command 0f is not modelled`, then sources 4, 3, 2, 1 (`the USB loader`). The marker at on-chip `0x3000` was not written.
Neither `ff` nor `0f` is in `camera/flash.md` "Commands" (which lists `9f`, `03`, `05`, `35`, `06`, `02`, `20`, `d8`, `c7`). So I could not tell from the reference what the BootROM expects from the chip at this point, and I did not guess a reply.
The header itself may also be wrong (the flag and read-mode values are the reference's "here" values, not checked); this is not established.

## Where the reference is incomplete, wrong or misleading

Each item says whether I **saw** it (in a program's or the emulator's output) or **inferred** it from reading.

1. **The pin set-up of `camera/screen.md` "Set-up" step 2 gives registers as `0x8380`, `0x8040`, `0x8100` for pins in banks C and E.** Those are bank A's addresses. The bank offsets (`+8` for C, `+0x10` for E) are only in `soc/gpio.md` "Registers of a bank". A reader who takes the table literally writes to bank A. (**inferred** from reading; I applied the offsets.)
2. **The panel "on" and "out of sleep" commands and the maker's set-up are described as needed for a picture, but the emulator says what the camera's panel shows without the maker's set-up "is not known".** I could not tell from the reference whether this is the cause of my black screen. (**seen** in the emulator's log.)
3. **The screen's pin step says "PE2 must be high again before the frame starts", and `display.md` says the data line must be high at step 8, but where PE2's level is read is given only as "bit 2 of `0x8010`".** That is the level register of bank E (`0x8010`); the page does not say so in the same place. I used it. (**inferred**.)
4. **`display.md` step 6 lists 40 filter words but says "whether a picture at 1 to 1 comes out right with them left at zero was not tried: write them".** I wrote them; the picture did not appear, so this is not the missing piece, but the reference does not say what the words do. (**seen**: no difference in the emulator output.)
5. **`camera/power.md` "The bus" step 1 says "set 0x140 in `0x88e0`" and separately "set bit 6 of `0x88e0` once".** The first already sets bit 6 each time. Works; the wording is misleading. (**seen** in the emulator trace.)
6. **The reset-line field `29:27 = 2`** is marked "probably" (F, I). The emulator accepted the write and logged `panel: hardware reset`. (**seen** in the log.)
7. **`soc/programs.md` warns that `l.ori` truncates a constant to 16 bits.** Confirmed: my constants went through `movhi`/`ori` with `hi()`/`lo()`. (**seen**.)
9. **The BootROM's flash start-up sends the commands `ff` and `0f` (seen in the emulator's log), and neither is in `camera/flash.md` "Commands".** The command table is not complete for what the ROM does; a program that wants to start from the flash cannot be checked against the reference alone. (**seen** in the log; the chip's meaning is **unknown** to me.)
8. **`soc/interrupts.md` step 1 says the stub at `0x50` sits in on-chip RAM "the usual place"**, and the vector base register `0x0050` must be written even when it is 0. Both worked as written. (**seen**.)

## Commands

    cd reference-check/tests/screen   && or1k-elf-as -o s.o screen.S && or1k-elf-ld -Ttext=0x02000000 -o s.elf s.o && or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 s.elf screen.bin
    cd reference-check/tests/timer-irq && or1k-elf-as -o i.o irq.S && or1k-elf-ld -Ttext=0x02000000 -o i.elf i.o && or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 i.elf irq.bin
    ../../emu/target/release/vpcemu --ram 2000000:irq.bin --entry 2000000 --seconds 1 --dump 2110000:4:count.bin
