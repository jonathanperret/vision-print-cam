# Interrupts and CPU registers: what is known

2026-12-23, cloud session. Static reading of `dumps/stock-flash.bin` and `dumps/bootrom.bin`, compared with the public
[OpenRISC 1000 Architecture Manual 1.4](https://raw.githubusercontent.com/openrisc/doc/master/openrisc-arch-1.4-rev0.pdf). **None of our
images has used an interrupt on the camera.** The tests that would settle the open points are in `../CAMERA-TESTS.md`.

## Compared with the OpenRISC manual

| | Manual | This chip | Read where |
|---|---|---|---|
| Vector spacing | `0x100` | `0x10` | vendor table, flash `0x220..`, copied to SRAM `0x20..`; SDK `research/spi-boot-recovery.md` |
| Tick timer vector | `0x500` | `0x50`, used as a general interrupt entry | dispatcher `0x02027010` |
| External interrupt vector | `0x800` | `0x80` | dispatcher `0x02026f30` |
| Enable bits | SR (`0x11`) bit 1 TEE, bit 2 IEE | SPR `0x18` bits 1 and 2 | stock `0x02027a84`, `0x02027a94` and others; BootROM `0x2160` (bit 1 only) |
| EPCR0, ESR0 | `0x20`, `0x40` | the same | both stubs save and restore them |
| Compare flag, carry | in SR, so saved in ESR and restored by `l.rfe` | the emulator needed this to stop random power-offs | `emu-rs/core/src/stock.rs` |

Whether `0x18` is the status register moved, a second name for it, or a separate interrupt-enable register is not known.

## Interrupt controller

| SPR | Use | State |
|---|---|---|
| `0x4800` | bit n enables line n (set/clear routine `0x02027104`) | reads `00808000` in the loader on the camera (`logs/lcdprobe-*.json`): lines 15 and 23 |
| `0x4804` | bit n = 1 sends line n to vector `0x50` (routine `0x0202714c`); the stock firmware calls it once, for line 7 (`0x0203d374`) | never read on the camera |
| `0x480c` | number of the pending line: bits 0..4 for vector `0x50`, bits 16..20 for `0x80`; above 29 = none | read by the dispatchers |

- The table for `0x50` (`0x0206a17c`) has a handler for every line in use; the one for `0x80` (`0x0206a104`) lacks 16, 23 and 27.
- Lines: 0..3 timers, 14 capture, 15 USB, 22 JPEG decoder, 23 rotation engine. 16 (registers around `0xb840`) and 27 (around
  `0xd014`) are not identified; no call that enables 27 was seen.
- The BootROM uses line 15 (another USB set-up: line 29), enables only bit 1 of `0x18` (vector `0x50`), and no write of `0x4804` was
  found in it. So line 15 must reach `0x50` without set-up. **Inferred: most or all lines go to `0x50` at reset.** The emulator
  does the reverse (all to `0x80` except 16, 23, 27 and what the firmware routes); both tables treat the other lines alike, so the
  stock firmware runs either way. Change it once `0x4804` has been read.

## Read from the loader (test I3, 2026-12-23)

On the camera, loader entered with `0xDA` from the running stock firmware, read-only memory reads (`Cam.read_all`):

- SRAM `0x000..0x3ff` is byte-identical to the stock flash at `0x200..0x5ff`: the **stock firmware's** vectors and stubs, still there while the
  loader runs (`0x50` jumps to `0x1cc`, which calls `0x02027010`; `0x80` to `0x2a4`, which calls `0x02026f30`; `0x00` and `0x10` to `0x304`; the
  others to stubs that pass their own number to `0x1c2c`). The first 256 bytes read the same in two sessions.
- So this does not show the vectors the BootROM uses. The loader did not put a table of its own there; where its vectors are, or whether it
  polls, is still unknown.
- BootROM `0x100000..0x1003ff` reads as zeros through the loader too, so the zeros of the published image are not a dumping error.

## Who saves the registers

- Vector `0x50`: the stub (flash `0x3cc`; the BootROM's own at `0x4878` is alike) saves r2..r9, r11..r13, the odd registers r15..r31, EPCR
  and ESR.
- Vector `0x80`: the stub (flash `0x4a4`) saves only r9, EPCR and ESR, then calls C code that overwrites r3 and others. So the hardware
  probably keeps the interrupted registers. The manual's optional *fast context switching* (section 6.4, shadow register sets chosen by
  SR[CID], reachable through SPRs) would do it. Not shown that this chip has it; the emulator just keeps a copy.

## Also noted

- **144 MHz is the stock clock**, not an overclock: the flash bootstrap writes `885c=112a8800`, `8858=1123` (flash `0x15f4..0x1618`), or
  `885c=04650000`, `8858=1163` in its other branch, which looks like the same speed from another reference (inferred from the PLL2 pair
  scaling alike). `96 MHz` is what the BootROM's USB loader leaves. Printer strobes are counted in CPU loops: run that code at 144 MHz only.
- The first 1 KiB of the BootROM image reads as zeros; the reset code and the ROM's vectors should be there, so they are probably hidden (it reads as zeros on this camera too, see I3 above).
