# The stock bootstrap, read in full

Flash `0x200`–`0x21ff` of [the dump](../dumps/README.md), 16 sectors, which the stock header's code has the BootROM copy to the on-chip RAM from 0.
Read on 2026-12-26 in a disassembly of those bytes at address 0 (stock binutils 2.42: the words byte-swapped, then
`or1k-elf-objdump -D -b binary -m or1k -EB`). Nothing here was run but by the camera itself at each start. What a programmer needs from it is in
the hardware reference: [the RAM chip](../docs/hardware/soc/ram.md), [starting up](../docs/hardware/soc/boot.md).

Addresses below are on-chip ones; the flash offset is `0x200` more.

## How it gets there

The stock header ([boot.md](../docs/hardware/soc/boot.md#the-header)) has flag 0 of byte `0x0a` set, so the ROM calls the code at `0x4c` of the
sector, which it has read to `0x4a00`:

```
service 12, an empty table            writes no register
service 24: to 0, sector 1, 16 sectors, key 0
call 0x1238                           clock and RAM chip
return 0
```

The ROM then loads the application (994 sectors from sector 17) to `0x02000000` and enters address 0, the header's entry.

## Map

| At | What |
|---|---|
| `0x0000`–`0x00ff` | vectors: `0x00`, `0x10` to `0x304`; `0x50` to `0x1cc`, `0x80` to `0x2a4`; the others load their number and go to `0x1b8` |
| `0x0100`–`0x0157` | data |
| `0x01b8` | an exception: calls `0x1c2c`, then `l.rfe` |
| `0x01cc`, `0x02a4` | stubs of vectors `0x50` and `0x80`: save the registers the hardware does not give back and SPRs `0x20` and `0x40`, call the application at `0x02027010` and `0x02026f30` |
| `0x02e4` | writes `deaddead` to `0x43ffc` (no caller found) |
| `0x0304` | entry after the load: `0x340`; r1 = `0x023ffffc`; `0x760`; the application at `0x02000418`; if it returns, `0x384` |
| `0x0340` | copies the 256-byte page the ROM's stack pointer is in to `0x1e6c` (first the pointer itself is pushed) |
| `0x0384` | copies it back, takes the ROM's stack pointer again and returns where the ROM's call of the entry would have (the r9 that `0x340` pushed), with whatever the application left in r11. The `l.ori r11,r0,2` behind the `l.jr` is never run on a CPU without delay slots |
| `0x03d0` | power chip: write one register (command, value), `0x88e0` \|= `140` … &= ~`100`, no time limit |
| `0x043c` | UART: CR, LF |
| `0x04a4` | power chip: read register `54` |
| `0x0524` | wait: r3 turns of a loop of five instructions |
| `0x054c`, `0x05f4` | power chip memory: write (`53`), read (`52`): address, bytes |
| `0x06a8` | UART: one character |
| `0x0760` | SPR `0x50` = 0; bit 14 of `0x18`; `0x88dc` = `60`; UART on PA7 at 115200 as below |
| `0x0804` | 2 x (r3 x the word at `0x1fec` / r4): the battery's millivolts less 20 |
| `0x0830` | is the 32768 Hz oscillator running? |
| `0x0904` | pins of the RAM chip |
| `0x0b28`–`0x0e2c` | a table of bits at `0x1f6c` and a search in it for the middle of a square of good values (no caller found) |
| `0x0e30` | RAM test: writes one word every 512 bytes from `0x02000000` to `0x023fffff` (every 1024 to `0x027fffff` for the 8 MiB kind), reads them back |
| `0x0ef4` | timing by trial, prints `PSRM TUN,x:,y:`: tries the two numbers of `0xf81c` up and down from those in `0xf898` with the test above, takes the middles. **Nothing calls it** |
| `0x1238` | clock and RAM chip, below |
| `0x1c2c` | the exception handler: watchdog to `50005`, bit 5 of power register `54`, ADC channels 9 and 11 three times; if the battery is above 3700 mV it stops in a loop (so the watchdog restarts the chip), else it turns the camera off (gates closed; PD1, PA8, then PA6 and PA7 made outputs, low; `0x8868` bits 5, 12, 21 cleared; power registers `42` = `e0`, `40` = `02`, for ever) |

So the reference's earlier line "timing of the RAM chip, by writing and reading all of it: what was in the RAM is lost" was wrong: that routine is
there and is not called. The start that runs does not write to the RAM chip.

## `0x1238`: clock and RAM chip

```c
R[0x8340] = R[0x8340] & ~0x3ff | 0xc0              // UART output on PA7, no input
R[0x8100] |= 0x80;  R[0x8040] &= ~0x80
R[0x9084] = 1249;  R[0x908c] |= 0x30;  R[0x9080] |= 0x10
R[0x8868] = R[0x8868] & ~0x6000 | 0x4000;  wait(20)
R[0x8868] = R[0x8868] & 0xf07fffff | 0x04000000
R[0x8868] |= 0x00400000;  wait(500)
R[0x880c] = 0x5500                                 // watchdog stopped
crystal = oscillator_runs()                        // 0x830
if (crystal) { R[0x885c] = 0x112a8800;  R[0x8858] = 0x1123 }
else {                                             // an RC oscillator in the power chip, trimmed by the third factory word
    w = (m32(0x4fac) & 0xffffff) >> 1
    b = w & 0x7e0000 ? (w & 0x7e0000) >> 17 : 32
    a = w & 0xffff;  a = a ? min(a + a / 416, 0xffff) : (b = 24, 0xf8d0)
    power_write(0x33, a & 0xff);  power_write(0x35, a >> 8);  power_write(0x49, b * 2 | 1)
    R[0x8848] |= 0x08000000
    power_write(0x55, power_read(0x54) | 0x31)
    R[0x885c] = 0x04650000;  R[0x8858] = 0x1163
}
if (crystal) { R[0x8864] = 0x0bebc200;  R[0x8860] = 0x1623 }
else         { R[0x8864] = 0x030d4000;  R[0x8860] = 0x1663 }
R[0x884c] = R[0x884c] & ~0xff | 1
R[0x8848] |= 3;  wait(500)
power chip memory[8] = crystal ? 0xaa : 0          // R[0x88e0] |= 0x100; bytes 0x53, 8, value; each waited for 32768 turns at most
t = m32(0x4fac) >> 24 & 0x1f;  if (t) R[0x8868] = R[0x8868] & 0xffe0ffff | t << 16
c = m32(0x4fa8) & 0x7f;  m32(0x1fec) = c ? c + 737 : 800
ram_pins()                                         // 0x904
for (kind = 0; kind < 4; kind++) {
    R[0x880c] = 0x5500
    R[0x8884] &= ~1;  wait(100);  R[0x8884] |= 1;  wait(1000)
    do {
        while ((v = R[0xf818]) & 0x80808000)       // one more in each field whose flag is set
            R[0xf818] = v & 0xf8f8f8ff | f(v, 8, 15) << 8 | f(v, 16, 23) << 16 | f(v, 24, 31) << 24
        wait(10000)
    } while (R[0xf818] & 0x80808000)               // f(v, low, flag) = (v >> low & 7) + (v >> flag & 1)
    "PSRM:" CR LF CR LF
    the writes of this kind, then until (R[0xf860] == 3)      // 15 for kinds 2 and 3
    R[0xf840];  CR LF;  a = R[0xf844];  CR LF;  b = R[0xf848];  CR LF
    if (kind == 0 && (a & 0x1f) == 13 && (b & 0x18) == 0x08) { "4MB" CR LF "pass";  break }
    if (kind == 1 && (a & 0x1f) == 13 && (b & 0x18) == 0x10) { "8MB" CR LF "pass";  break }
}                                                  // kinds 2 and 3 can never pass
if none: "err"
CR LF;  R[0xf8ac] &= ~0x6000

0x830 oscillator_runs():
    R[0x8848] |= 0x01000000
    R[0x9800] = 0x700;  R[0x9808] = 0x3fff;  R[0x9804] = 0;  R[0x9800] |= 1
    for (n = 0xffff; R[0x9804] <= 16; ) if (--n == 0) return 0
    for (n = 20; n; n--) { R[0x9804] = 0;  wait 28000 turns;  R[0x880c] = 0x5003d;  if (R[0x9804] > 600) break }
    return 1

0x904 ram_pins():
    for (i = 0; i < 13; i++) { R[0x8288] |= 0x4000 << i;  R[0x8288] |= 1 << i;  R[0x8280] |= 0x4000 << i }
```

The writes of each kind, in the order of the code (kind 0 is what the reference gives; `r14` is `80000000`):

| Register | Kind 0 | Kind 1 | Kind 2 | Kind 3 |
|---|---|---|---|---|
| `f88c` | | | `10000`, wait(500), then the value read from `0xf844` in the turn before | |
| `f804` | `80000001` | `80000003` | `8000000b` | `80000017` |
| `f820` | | | 7, wait(1000) | 7, wait(1000) |
| `f828` | `0140752b` | `0000752b` | `6141` | `7531` |
| `f82c` | `191` | `752b0191` | `43` | `51` |
| `f830` | `24b` | `633` | `28b` | `313` |
| `f834` | `00030d40` | `00030d18` | | |
| `f838` | `000186a0` | `0001868c` | | |
| `f868` | `7536` | `7530` | 5 | `25e` |
| `f86c` | `10` | `10` | `e` | `10` |
| `f870` | `7534` | `752f` | `2d71` | `4e30` |
| `f874` | `000186a6` | `00018692` | `682` | `25e` |
| `f878` | `10` | `10` | `25` | `2c` |
| `f87c` | `7534` | `7533` | `616a` | `755c` |
| `f858` | `0008000b` | `0004000c` | `0005000a` | `00050003` |
| `f85c` | `0103000c` | `0107000e` | `000c000c` | `000e000e` |
| `f864` | `80030d40` | `80030d40` (before `f858`) | | |
| `f83c` | `8019` | `00072010` | `00408f1d` | `ff418f2d` |
| `f810` | `000f0003` | `000f0003` | | |
| `f884` | `408a` | | | |
| `f880` | `01070007` | `01080008` | `01060006` | `01050005` |
| `f888` | | | `19` | `17` (after `f800`) |
| `f8a4` | 0 | `d0` | 1 | `d2` |
| `f890` | `c9` | `c9` | `22` | `29` |
| `f894` | 5 | 1 | 3 | 5 |
| `f800` | 1 | 1 | 1 | 1 |

In kinds 1 to 3 a few writes come in another order than the rows (the code has them as listed in the disassembly from `0x18d0`, `0x19b4`, `0x1a8c`).

`0d` in the low five bits of the second answer is the maker's code that serial PSRAM chips of AP Memory give to "read ID" (general knowledge, not
checked against a part); "PSRM" fits. The emulator answers what makes kind 0 pass, so its log (`PSRM:`, `4MB`, `pass`) is not evidence of what the
camera has; nobody has read the UART of a camera. That it is kind 0 is inferred from the 4 MiB our programs use.

## What the application finds

PLL1 at 144 MHz, `0x9800` = `701`, `0x9808` = `3fff`; the watchdog stopped; vectors at 0 with bit 14 of `0x18`; UART on PA7 at 115200; r1 =
`0x023ffffc`, r9 back into the bootstrap; `0x1fec` the battery's calibration; power chip memory 8 = `aa`; the ROM's stack page at `0x1e6c`.
The RAM chip holds what it held, but for the application just loaded.
