# Flash SPI

The controller that reads and writes the flash chip. The chip itself: [../camera/flash.md](../camera/flash.md). Reading, erasing and programming as described here work on the camera (M).

**Nothing on this page should make anyone write to the flash of a camera without its owner's word.** A bad header or a half-written flash leaves a camera that starts only by USB, if at all.

## Registers

| Register | Meaning | Known |
|---|---|---|
| `SPI0_CON` (`0x9000`) | control: 0 on, 1 DMA, 5 the key counts, 7 receive, 14 chip select high (deselected) | F M |
| `SPI0_DMACON` (`0x900c`) | DMA mode: `0x85` to read, `0x05` to write; 19:18 cleared after | F M |
| `SPI0_START` (`0x9244`) | start: `1` one byte; `0x20000` then `2` a DMA transfer | F M |
| `SPI0_PND` (`0x9248`) | done: bit 0 the byte, bit 1 the DMA. A bit stays set until the next start of its kind (a write of 1, or of 2, to `SPI0_START`) clears it (I: code that starts and then waits for the bit works, M; the moment it falls was not measured); writing 0 here clears both (F) | F M |
| `SPI0_BAUD` (`0x924c`) | divider: 36 MHz / f − 1; 5 for 6 MHz | F |
| `SPI0_DATA` (`0x9250`) | byte to send, byte received | F M |
| `SPI0_DMALEN` (`0x9254`) | DMA: words of 32 bits, less one | F M |
| `SPI0_DMAADR` (`0x9258`) | DMA: address in RAM | F M |
| `SPI0_25C` (`0x925c`) | `0x06000000` before each DMA | F, ? |
| `SPI0_KEYFB` (`0x9264`), `SPI0_KEY` (`0x9268`) | key: feedback, state | M |
| `SPI0_260` (`0x9260`) | 16-bit check value (a CRC, I) of what is read while bit 4 of `SPI0_CON` is set; the BootROM sets it to `ffff` before a read and compares it after ([bootrom](bootrom.md#flash)). Its polynomial is not known | F |
| `SPI0_04` (`0x9004`), `SPI0_08` (`0x9008`), `0x926c`–`0x927c` | settings of the mapped window: how the BootROM works them out is in [bootrom](bootrom.md#flash) | F for the values, ? for the bits |

Real clock on the pin: CPU clock / 4 / (n + 1), n in `SPI0_BAUD` (`0x924c`): with n = 5, 6 MHz at 144 MHz and 4 MHz at 96 MHz (F, by the arithmetic of code that sets it at 144 MHz; I at 96); 4096 bytes take 5.5 ms (M), which fits 6 MHz on one line.
Faster works, with the same command `0x03` and at a CPU clock of 144 MHz: 344,064 bytes read by DMA in pieces of 4096, five times at each clock, took 464 ms at n = 5, 310 at 3 (9 MHz), 233 at 2 (12 MHz) and 156 at 1 (18 MHz), every byte right.
**At n = 0 (36 MHz) nearly every byte was wrong** (M, one camera, chip `5e4015`).

## Set-up

1. `CLK_CON2` (`0x8850`) 31:28 = 3; clear bit 3 of `CLK_GAT1` (`0x8844`), bit 20 of `CLK_GAT0` (`0x8840`).
2. `PMUX_CON1` (`0x8344`) 21:20 = 1; PA8, PA10, PA11 (mask `d00`) set in `GPIOA_FEN` (`0x8100`), outputs in `GPIOA_DIR` (`0x8040`); PA10 high.
3. `SPI0_CON` (`0x9000`) = `0x01115005`; `SPI0_04` (`0x9004`), `SPI0_08` (`0x9008`), `SPI0_DMACON` (`0x900c`) = 0.
4. `SPI0_START` (`0x9244`) = `03ff0000`; `SPI0_PND` (`0x9248`) = 0; `SPI0_BAUD` (`0x924c`) = 5; `SPI0_DATA` (`0x9250`), `SPI0_DMALEN` (`0x9254`), `SPI0_DMAADR` (`0x9258`), `SPI0_25C` (`0x925c`) = 0; `SPI0_260` (`0x9260`) = `ffff`; `SPI0_KEYFB` (`0x9264`) = `ffffffff`; `SPI0_KEY` (`0x9268`) = 0; `SPI0_26C` (`0x926c`) and `SPI0_270` (`0x9270`) = `0fffffff`; `SPI0_274` (`0x9274`), `SPI0_278` (`0x9278`), `SPI0_27C` (`0x927c`) = 0.

(M: these values work. What the fixed ones of step 4 mean is not known, but for those in the table.)

The BootROM reads the same chip with `CLK_CON2` (`0x8850`) 31:28 = 1 and PA8 an input, PA10 and PA11 outputs (F M); the cameras as sold with 3 and all three outputs (F M). So neither the 3 nor PA8's direction is shown to be required, and what bits 31:28 choose is not known.

## One command

1. Clear bit 14 of `SPI0_CON` (`0x9000`): chip selected.
2. For each byte to send: clear bit 7; `SPI0_DATA` (`0x9250`) = byte; `SPI0_START` (`0x9244`) = 1; wait for bit 0 of `SPI0_PND` (`0x9248`).
3. For each byte to receive: set bit 7; `SPI0_DATA` = `ff`; `SPI0_START` = 1; wait; read `SPI0_DATA`.
4. Or a block: invalidate its cache lines; set bit 1 of `SPI0_CON`, `0x85` in `SPI0_DMACON` (`0x900c`) (`0x05` to send); `SPI0_DMALEN` (`0x9254`), `SPI0_DMAADR` (`0x9258`), `SPI0_25C` (`0x925c`); `SPI0_START` = `0x20000`, then 2; wait for bit 1 of `SPI0_PND`; clear bit 1 of `SPI0_CON` and bits `c00ff` of `SPI0_DMACON`; invalidate the cache lines again.
5. Set bit 14: the command ends.

The chip's commands are in [../camera/flash.md](../camera/flash.md#commands).

## Example

The set-up, and one command: the chip's identity (`9f`, three bytes) to r5. Only reading is shown: **commands that erase or program are left out on purpose.** It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it.

```
    field   CLK_CON2, CLK_CON2_SPI0DIV, 0x30000000 # 1
    clrb    CLK_GAT1, CLK_GAT1_SPI0CLK      #    clock gates: bit 3 there, bit 20 here
    clrb    CLK_GAT0, CLK_GAT0_SPI0
    field   PMUX_CON1, PMUX_CON1_SPI0, PMUX_CON1_SPI0_PA8_10_11 # 2: pin mux 5 = 1
    setb    GPIOA, 0x400                    #    PA10, the chip select, high
    setb    GPIOA_FEN, 0xd00
    clrb    GPIOA_DIR, 0xd00
    wr      SPI0_CON, 0x01115005            # 3
    wr      SPI0_04, 0
    wr      SPI0_08, 0
    wr      SPI0_DMACON, 0
    wr      SPI0_START, 0x03ff0000          # 4
    wr      SPI0_PND, 0
    wr      SPI0_BAUD, 5                    #    6 MHz at 144 MHz
    wr      SPI0_DATA, 0
    wr      SPI0_DMALEN, 0
    wr      SPI0_DMAADR, 0
    wr      SPI0_25C, 0
    wr      SPI0_260, 0xffff
    wr      SPI0_KEYFB, 0xffffffff
    wr      SPI0_KEY, 0
    wr      SPI0_26C, 0x0fffffff
    wr      SPI0_270, 0x0fffffff
    wr      SPI0_274, 0
    wr      SPI0_278, 0
    wr      SPI0_27C, 0

    clrb    SPI0_CON, SPI0_CON_DESEL # 1: selected
    l.addi  r3, r0, 0x9f            # 2: the command
    l.jal   flash_send
    l.jal   flash_receive           # 3: three bytes, the first highest
    l.slli  r5, r3, 16
    l.jal   flash_receive
    l.slli  r3, r3, 8
    l.or    r5, r5, r3
    l.jal   flash_receive
    l.or    r5, r5, r3
    setb    SPI0_CON, SPI0_CON_DESEL # 5: deselected: the command ends
    l.j     flash_end

flash_send:                         # sends the byte in r3
    l.mfspr r4, r0, SPI0_CON
    l.addi  r6, r0, -129            # clear bit 7: the mask ffffff7f
    l.and   r4, r4, r6
    l.j     flash_byte
flash_receive:                      # the byte received comes in r3
    l.mfspr r4, r0, SPI0_CON
    l.ori   r4, r4, SPI0_CON_RX     # set bit 7
    l.addi  r3, r0, 0xff
flash_byte:
    l.mtspr r0, r4, SPI0_CON
    l.mtspr r0, r3, SPI0_DATA
    l.addi  r4, r0, 1
    l.mtspr r0, r4, SPI0_START      # start: one byte
1:  l.mfspr r4, r0, SPI0_PND        # wait for bit 0
    l.andi  r4, r4, SPI0_PND_BYTE
    l.sfeqi r4, 0
    l.bf    1b
    l.mfspr r3, r0, SPI0_DATA
    l.jr    r9
flash_end:
```

Run in an emulator of this camera: r5 was `5e4015`, the identity the emulator's chip is given, and
the log had no complaint. The emulator does not look at the divider.
**Run on the camera**: r5 was the identity of a chip these cameras have.

The CPU cannot read the flash as memory: no such window (memory-mapped flash, XIP) is known. A program has to copy what it needs.

## The key

With bit 5 of `SPI0_CON` (`0x9000`) set, what comes in is XORed with a sequence (M, exact over 4,352 bytes). `SPI0_KEY` (`0x9268`) is the state of a 32-bit shift register (an LFSR), `SPI0_KEYFB` (`0x9264`) its feedback:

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
