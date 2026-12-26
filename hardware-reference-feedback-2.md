# Feedback on `docs/hardware`, second file: the peripherals left over

Tested on 2026-12-26 against the reference and emulator of commit `783836e`. It adds to `hardware-reference-feedback.md` and does not repeat it; the owner's requirements listed there apply here too.

Same method: assembly programs written from `docs/hardware` and the usage notes of `emu/README.md`; no source code, nothing from `re/`. Nothing was run on the camera, and the emulator is not evidence.

## Worked as written

- Illegal instruction (`l.adrp`, vector `0x70`); unaligned load skipped; division by zero.
- Tearing line: periods of exactly 624 ticks (with `--te-ms`, see below).
- Clock read, alarm set and pending; turning off.
- I2C: sensor ID `39`.
- Capture of a 320 x 240 NV21 picture, shown through the compositor.
- JPEG encode: the file opens on a computer and shows the picture. Decode, with one workaround (gap 1).
- USB: the emulator's host enumerated a minimal device (device and configuration descriptors, address, configuration).

## Gaps in the reference, most useful first

1. **JPEG decode, `0xc04c`** (`soc/jpeg.md`). "`902402` and which tables each component uses" does not say how that is coded. With the plain value, a standard JPEG (luma and chroma with their own Huffman tables) "does not decode".
   It decoded once both used the same tables. The bits need writing out.
2. **JPEG encode, `0xc0a4`** (`soc/jpeg.md`). "`0xc0a4` = 8 and `0xc0a4` = 800": the base of `800` is not clear. The encoder finished with decimal 800 (`0x320`) and not with `0x800`.
   One of the page and the emulator is wrong, or the number needs its base.
3. **Data only in the flash or in driver code** (requirements 1 to 3 of the first file):
   - I2C pin set-up: `soc/i2c.md` says "see `bus_setup`", a function of a program.
   - Sensor register table (already reported). The emulator delivers no frame until registers have been written.
   - Filter words: 24 for the sensor input (`soc/capture.md`) and 40 for JPEG (`soc/jpeg.md`) are counted but not given. The test left them zero.
4. **USB, sending on endpoint 0** (`soc/usb.md`). Reading the setup packet is described, sending the answer is not. Writing bytes to `0xa080` and then setting bits 1 and 3 of `CSR0`, as the MUSB manual has it, worked.
   The page should also say that the program has to read the event registers: the emulator's host did nothing until it did.
5. **Exception handlers** (`soc/cpu.md`, "Exceptions"). Which registers a handler of `0x20`-`0x70` must save is not said (`soc/interrupts.md` covers `0x50` and `0x80` only), nor that `0x0040` holds the faulting instruction and has to be raised by 4 to go past it. The latter worked for `l.adrp`.

## Emulator limits to fix

As before: fix, or say so in `emu/README.md`.

1. **A register that does not exist** reads 0 and raises nothing. The reference says `65803200`, then vector `0x20`.
2. **The free counter** (`0x9900`-`0x9908`) is not modelled: it stays 0.
3. **The tearing event** (bit 4 of `0xa804`) never comes without `--te-ms`, so the documented wait hangs. The README says the measured period is the default.
4. **Capture, bit 19 of `0xb008`** never clears, so step 7 of `soc/capture.md` hangs unless the program applies the "at most 60 ms".
5. **Capture frames depend on register writes to the sensor.** After the ID read and one write, none came; after about 350 dummy writes, one did. The rule is not in the README.
6. **The microphone is not modelled**, yet bit 2 of `0x9114` says at once that the buffer is full; nothing is written to it.
7. **Missing filter words are accepted** (capture and JPEG), as are wrong USB transceiver steps: `0x9840` is only stored.

## Not tried

Pin interrupts (the reference says which pin is which source is unknown), the second JPEG block, the second I2C, bulk and isochronous USB, the raw picture path, overlays during JPEG encoding, waking by the alarm.
