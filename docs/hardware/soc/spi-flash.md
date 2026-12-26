# Flash SPI

The controller that reads and writes the flash chip. The chip itself: [../camera/flash.md](../camera/flash.md). Reading, erasing and programming as described here work on the camera (M).

**Nothing on this page should make anyone write to the flash of a camera without its owner's word.** A bad header or a half-written flash leaves a camera that starts only by USB, if at all.

## Registers

| Register | Meaning | Known |
|---|---|---|
| `0x9000` | control: 0 on, 1 DMA, 5 the key counts, 7 receive, 14 chip select high (deselected) | F M |
| `0x900c` | DMA mode: `0x85` to read, `0x05` to write; 19:18 cleared after | F M |
| `0x9244` | start: `1` one byte; `0x20000` then `2` a DMA transfer | F M |
| `0x9248` | done: bit 0 the byte, bit 1 the DMA. A bit stays set until the next start of its kind (a write of 1, or of 2, to `0x9244`) clears it (I: code that starts and then waits for the bit works, M; the moment it falls was not measured); writing 0 here clears both (F) | F M |
| `0x924c` | divider: 36 MHz / f − 1; 5 for 6 MHz | F |
| `0x9250` | byte to send, byte received | F M |
| `0x9254` | DMA: words of 32 bits, less one | F M |
| `0x9258` | DMA: address in RAM | F M |
| `0x925c` | `0x06000000` before each DMA | F, ? |
| `0x9264`, `0x9268` | key: feedback, state | M |
| `0x9260` | 16-bit check value (a CRC, I) of what is read while bit 4 of `0x9000` is set; the BootROM sets it to `ffff` before a read and compares it after ([bootrom](bootrom.md#flash)). Its polynomial is not known | F |
| `0x9004`, `0x9008`, `0x926c`–`0x927c` | settings of the mapped window: how the BootROM works them out is in [bootrom](bootrom.md#flash) | F for the values, ? for the bits |

Real clock on the pin: CPU clock / 4 / (n + 1), n in `0x924c`: with n = 5, 6 MHz at 144 MHz and 4 MHz at 96 MHz (F, by the arithmetic of code that sets it at 144 MHz; I at 96); 4096 bytes take 5.5 ms (M), which fits 6 MHz on one line.

## Set-up

1. `0x8850` 31:28 = 3; clear bit 3 of `0x8844`, bit 20 of `0x8840`.
2. `0x8344` 21:20 = 1; PA8, PA10, PA11 (mask `d00`) set in `0x8100`, outputs in `0x8040`; PA10 high.
3. `0x9000` = `0x01115005`; `0x9004`, `0x9008`, `0x900c` = 0.
4. `0x9244` = `03ff0000`; `0x9248` = 0; `0x924c` = 5; `0x9250`, `0x9254`, `0x9258`, `0x925c` = 0; `0x9260` = `ffff`; `0x9264` = `ffffffff`; `0x9268` = 0; `0x926c` and `0x9270` = `0fffffff`; `0x9274`, `0x9278`, `0x927c` = 0.

(M: these values work. What the fixed ones of step 4 mean is not known, but for those in the table.)

The BootROM reads the same chip with `0x8850` 31:28 = 1 and PA8 an input, PA10 and PA11 outputs (F M); the cameras as sold with 3 and all three outputs (F M). So neither the 3 nor PA8's direction is shown to be required, and what bits 31:28 choose is not known.

## One command

1. Clear bit 14 of `0x9000`: chip selected.
2. For each byte to send: clear bit 7; `0x9250` = byte; `0x9244` = 1; wait for bit 0 of `0x9248`.
3. For each byte to receive: set bit 7; `0x9250` = `ff`; `0x9244` = 1; wait; read `0x9250`.
4. Or a block: invalidate its cache lines; set bit 1 of `0x9000`, `0x85` in `0x900c` (`0x05` to send); `0x9254`, `0x9258`, `0x925c`; `0x9244` = `0x20000`, then 2; wait for bit 1 of `0x9248`; clear bit 1 of `0x9000` and bits `c00ff` of `0x900c`; invalidate the cache lines again.
5. Set bit 14: the command ends.

The chip's commands are in [../camera/flash.md](../camera/flash.md#commands).

The CPU cannot read the flash as memory: no such window (memory-mapped flash, XIP) is known. A program has to copy what it needs.

## The key

With bit 5 of `0x9000` set, what comes in is XORed with a sequence (M, exact over 4,352 bytes). `0x9268` is the state of a 32-bit shift register (an LFSR), `0x9264` its feedback:

    step(k) = k & 1 ? ((k ^ feedback) >> 1) | 0x80000000 : k >> 1

- DMA: each word (little endian) is XORed with the state, then one step.
- Byte by byte: one step, then the byte is XORed with the low 8 bits.
- The address does not count; the state goes on from one reading to the next. State 0 changes nothing.

The ROM's start-up can set a key from the first factory word (probably eFuse), with feedback `eff43caf`; it uses it only for a program whose header asks ([boot.md](boot.md#the-header)), and the cameras as sold do not. Whether data **sent** to the chip are changed too was not tried, since a changed command could be an erase.

## Traps

- One command from select to deselect must not be mixed with another user's: the controller keeps no queue.
- The clock and pin fields are shared; put them back as found if another program follows.
- The ROM needs the flash only at the start.

**Sources.** [What the key does, measured](../../../re/bootrom-hidden.md#what-the-flash-key-does); [the flash chip's identity in the original firmware](../../../re/flash-id.md).
