# irqtests: the interrupt tests in one RAM image

Runs I1, I2 and I4 to I8 of [CAMERA-TESTS.md](../CAMERA-TESTS.md) (I3 was done from the loader). Background: [re/interrupts.md](../re/interrupts.md).
**Ran on the camera three times on 2026-12-23**: build `22c61f3831ae71b7` stopped at the first interrupt (the loader leaves the CPU on the BootROM's vectors),
`3256718aeaff9cfa` settled I4, I5 and I7. Results: `re/interrupts.md`. Build `c4ea22597c035475` reads the return address from the right register and ran everything, I8
included; the reads meant for SHUTTER were made over USB instead, and none froze the camera. RAM only. No flash, card, sensor or printer driver is in the image.

| Part | When | What |
|---|---|---|
| I1 | by itself, about 15 s for all of this part | `0x4804`, `0x4800`, `0x480c` as found, before the SDK masks anything |
| I2, first half | | SPR `0x18` with the compare flag and the carry clear, then set |
| I4, I5 | | one timer 3 interrupt through vector `0x50`, then `0x80`: a) program flags set, handler leaves them clear; b) handler returns with every register changed; c) the wait counts instructions, so a skipped or repeated one shows; d) both enable bits set |
| I7, after I8 | | timers 2 and 3: both pending (a to d), the handler allows interrupts again (e, f), the second arrives while the other vector's handler runs (g, h) |
| I8 | | 2000 interrupts a second for 2 s in each of: idle loop, USB and keys served, screen DMA as well. The delay is timer 3's count on entry. Skipped unless I4 showed that interrupted code comes back intact |
| I2, second half; I6 | on SHUTTER | SPR `0x11`, then configuration registers and `0x40a`, `0x42a`, `0x44a` (r10 of register sets 0 to 2) |

A register that the chip lacks stops the CPU until the watchdog restarts the camera, hence SHUTTER for the last part. No read of `0x11` was found
in the stock firmware, so it is there too. Each register is named in the log and on the screen 0.7 s before it is read. After a freeze:
launch again, press DOWN until the register after it is shown, SHUTTER.

Keys: UP, DOWN choose the register; SHUTTER reads from there to the end of the list; M prints the log again, one page per press; POWER held 3 s turns
the screen off, and the camera goes off when it is let go.

## Safety

- If the head supply PB6 reads high, nothing is run. Otherwise PA9 (strobe) is driven low first, with printer1's code, which ran on the
  camera. PB6 and PE15 are never written.
- Only lines 2 and 3 (timers 2 and 3) are ever enabled. Every test is one shot except I8. A run takes at most 8 interrupts, then returns to its
  end with everything masked. The wait is a fixed run of instructions, so an interrupt that never comes does not hang.
- The two vector slots are put back at the end. A freeze restarts the camera into the stock firmware (watchdog).

## Files

`stubs.S`: vectors, handlers, the wait. `main.c`: the tests, what they conclude, the screen. `irq.h`: the on-chip RAM both use (`0x3600..0x3a8f`).
`run_emu_checks.sh` and `check.py`: ten runs in the emulator as measured on the camera and with **invented** CPU behaviours (`VPCEMU_IRQ`, `emu-rs/core/src/irq.rs`): each must be
reported for what it is, and nothing but the listed registers may be written. It needs `emu-out/printer1.json`, the write list of printer1:

    VPCEMU_TIMER3=1 VPCEMU_WTRACE=/dev/stdout ../emu-rs/target/release/vpcemu-rs doom --manifest ../printer1/build/printer1.manifest.json \
        --no-wad --headless --seconds 14 --key 7:POWER:4.5 2>/dev/null | python3 check.py aggregate emu-out/printer1.json
