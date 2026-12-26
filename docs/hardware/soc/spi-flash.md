# Flash SPI

The controller that reads and writes the flash chip. What the flash holds: [../camera/flash.md](../camera/flash.md). Reading works on the camera (M, [flash.rs](../../../rust-sdk/jt5295/src/flash.rs)); stock `0x02029e74`–`0x0202a2f0` (F).

**Nothing on this page should make anyone write to the flash of a camera without its owner's word.** A bad header or a half-written flash leaves a camera that starts only by USB, if at all.

## Registers

| Register | Meaning | Known |
|---|---|---|
| `0x9000` | control: 0 on, 1 DMA, 5 the key counts, 7 receive, 14 chip select high (deselected) | F M |
| `0x900c` | DMA mode: `85` to read, `05` to write; 19:18 cleared after | F M |
| `0x9244` | start: `1` one byte; `20000` then `2` a DMA transfer | F M |
| `0x9248` | done: bit 0 the byte, bit 1 the DMA; cleared by the next start (I) | F M |
| `0x924c` | divider: 36 MHz / f − 1; 5 for 6 MHz | F |
| `0x9250` | byte to send, byte received | F M |
| `0x9254` | DMA: words of 32 bits, less one | F M |
| `0x9258` | DMA: address in RAM | F M |
| `0x925c` | `06000000` before each DMA | F, ? |
| `0x9264`, `0x9268` | key: feedback, state | M |
| `0x9260` | 16-bit check value (a CRC, I) of what is read while bit 4 of `0x9000` is set; the BootROM sets it to `ffff` before a read and compares it after ([bootrom](bootrom.md#flash)). Its polynomial is not known | F |
| `0x9004`, `0x9008`, `0x926c`–`0x927c` | settings of the mapped window: how the BootROM works them out is in [bootrom](bootrom.md#flash) | F for the values, ? for the bits |

Real clock on the pin: 144 MHz / 4 / (n + 1) by the stock firmware's arithmetic; 4096 bytes take 5.5 ms (M), which fits 6 MHz on one line.

## Set-up

1. `0x8850` 31:28 = 3; clear bit 3 of `0x8844`, bit 20 of `0x8840`.
2. `0x8344` 21:20 = 1; PA8, PA10, PA11 (mask `d00`) set in `0x8100`, outputs in `0x8040`; PA10 high.
3. `0x9000` = `01115005`; then the fixed values as in `set_up` of flash.rs.

## One command

1. Clear bit 14 of `0x9000`: chip selected.
2. For each byte to send: clear bit 7; `0x9250` = byte; `0x9244` = 1; wait for bit 0 of `0x9248`.
3. For each byte to receive: set bit 7; `0x9250` = `ff`; `0x9244` = 1; wait; read `0x9250`.
4. Or a block: drop its cache lines; set bit 1 of `0x9000`, `85` in `0x900c`; `0x9254`, `0x9258`, `0x925c`; `0x9244` = `20000`, then 2; wait for bit 1 of `0x9248`; clear them again; drop the cache lines again.
5. Set bit 14: the command ends.

Commands the stock firmware sends (F, [flash-id.md](../../../re/flash-id.md)): `9f` identity, `03` read, `05` status, `06` allow a write, `02` program a page of 256 bytes, `20` erase 4 KiB, `d8` erase 64 KiB, `c7` erase all. The chip
is held in 3-byte addresses. Status bit 0: busy (G).

The CPU cannot read the flash as memory: no such window is known. A program has to copy what it needs.

## The key

With bit 5 of `0x9000` set, what comes in is XORed with a sequence (M, 2026-12-25, [bootrom-hidden.md](../../../re/bootrom-hidden.md#what-the-flash-key-does), exact over 4,352 bytes). `0x9268` is the state of a 32-bit shift register, `0x9264` its feedback:

    step(k) = k & 1 ? ((k ^ feedback) >> 1) | 0x80000000 : k >> 1

- DMA: each word (little endian) is XORed with the state, then one step.
- Byte by byte: one step, then the byte is XORed with the low 8 bits.
- The address does not count; the state goes on from one reading to the next. State 0 changes nothing.

The ROM's start-up can set a key from the first factory word, with feedback `eff43caf`. The stock flash is not changed this way. Whether data **sent** to the chip are changed too was not tried, since a changed command could be an erase.

## Traps

- One command from select to deselect must not be mixed with another user's: the controller keeps no queue.
- The clock and pin fields are shared; put them back as found if another program follows.
- A program running from RAM can use the flash freely; the ROM needs it only at the start.
