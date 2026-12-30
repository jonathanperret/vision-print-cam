# Clocks, resets, supplies, watchdog

Registers `SYS_04` (`0x8804`) to `SYS_DC` (`0x88dc`); one line for each in [registers.md](registers.md). The supplies of the board (what keeps the camera on, the backlight) are in the PMIC: [../camera/power.md](../camera/power.md).

## Clocks

| Source | Rate | Goes to | Known |
|---|---|---|---|
| Oscillator | 32768 Hz | timer 0, PLLs | M: `TMR0_CNT` (`0x9804`) counts at this rate; its precision was not measured |
| PLL1 | 144 or 96 MHz; 192 works | CPU, and most peripherals through their dividers | M |
| PLL2 | `PLL2_RATE` (`0x8864`) = `0bebc200` = 200,000,000, `PLL2_CON` (`0x8860`) = `0x1623` | the PSRAM? | F, I |
| 288 MHz | 2 x 144 | sensor clock (`CLK_CON1` (`0x884c`) 12:8) | F |

PLL1's rate register holds twice its frequency in Hz: `112a8800` = 288,000,000 for 144 MHz, `0b71b000` = 192,000,000 for 96 MHz. By the same rule PLL2 runs at 100 MHz (I). Other values of PLL1: next section. PLL2 at more than 100 MHz: a program that raised it in steps, 108, 116, 125, 133, while running from the PSRAM crashed at one of them (M; which one, and whether the rate or the change itself did it, is not known).

### PLL1, the CPU's clock

| | `PLL1_RATE` (`0x885c`) | `PLL1_CON` (`0x8858`) | Known |
|---|---|---|---|
| 144 MHz | `112a8800` | `0x1123` | M |
| 96 MHz | `0b71b000` | `0x1623` | M: the BootROM's USB loader sets it |
| 192 MHz | `16e36000` | `0x1123` | M: beyond what the cameras as sold use |
| 144 MHz without the 32768 Hz oscillator, from one in the PMIC | `0x04650000` | `0x1163` | F, I: not seen in use |

**Faster than 144 MHz** (M, one camera). At 192 MHz a loop in the instruction cache ran 1.333 times as fast as at 144, against the 32768 Hz counter; screen, sound, card, keys and USB worked with their dividers set for it, for some minutes. With `PLL1_RATE` for 208 to 288 MHz and the same `PLL1_CON`, a program drew the right picture for half a second at each, but above 224 it went no faster; what the clock then was is not known. A program that waits for the PSRAM gains less: about 16% at 192 MHz for a game's picture. After a watchdog restart from 192 MHz the camera started as usual.

**From a reset** the CPU is not on a PLL: bits 1:0 of `CLK_CON0` (`0x8848`) are clear. The order that sets PLL1 and PLL2 and moves the CPU to PLL1, with the waits, is in [ram.md](ram.md#before-it-clocks),
since it must come before the PSRAM is started (F).

**The PSRAM does not answer while the clock changes.** The two writes and a wait of 500 loops must sit in one line of the instruction cache, or on chip:

```
    l.movhi r5, hi(PLL1_RATE_F144M)   # 0x112a8800
    l.ori   r5, r5, lo(PLL1_RATE_F144M)
    l.addi  r6, r0, PLL1_CON_F144M    # 0x1123
    .balignl 32, 0x15000000    # l.nop
1:  l.mtspr r0, r5, PLL1_RATE  # 28 bytes from here on
    l.mtspr r0, r6, PLL1_CON
    l.addi  r4, r0, 500
2:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    2b
    l.nop
    l.jr    r9
```

(M; make sure when building that the seven instructions from `1:` did come out within one 32-byte block.) Before it: timer 0 must run (`TMR0_CON` (`0x9800`) = `0x721`, `TMR0_PR` (`0x9808`) = `3fff`), and USB be detached: changed under a live link, USB could not send in 9 starts of 100 (M).

#### Example: to 144 MHz

All of it, for a program entered by the USB loader at 96 MHz. It takes as given r0 = 0, a stack, the watchdog fed and the macros of [the start-up of the examples](programs.md#the-start-up-of-the-examples), which holds these same steps.

```
    clrb    ICACHE_CON, ICACHE_CON_EN # the instruction cache emptied and on: the switch must run from it
    wr      ICACHE_INV, 0
    setb    ICACHE_CON, ICACHE_CON_EN
    clrb    USB0_POWER, USB0_POWER_SOFTCONN # USB let go: bit 6 of POWER (usb.md)
    wr      TMR0_CON, 0x721         # timer 0 runs
    wr      TMR0_PR, 0x3fff
    li      r5, PLL1_RATE_F144M     # 0x112a8800: twice 144,000,000
    l.addi  r6, r0, PLL1_CON_F144M  # 0x1123
    l.jal   to_144
    l.j     at_144

    .balignl 32, 0x15000000         # l.nop: the next seven instructions in one block of 32 bytes
to_144:
    l.mtspr r0, r5, PLL1_RATE
    l.mtspr r0, r6, PLL1_CON
    l.addi  r4, r0, 500             # the PSRAM does not answer meanwhile
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9
at_144:                             # from here on every divider and period is the one for 144 MHz
```

Run in an emulator of this camera, entered at 96 MHz: its clock went to 144 MHz, and a wait counted
for 144 MHz then took its time.
**Run on the camera**, entered at 96 MHz: a wait counted for 144 MHz took its time by timer 0.
The emulator takes the change at once, with the PSRAM answering all the while: it does not tell
whether the seven instructions lie where they must.

**Peripherals count their dividers from the CPU's clock**, and the values given in these pages are for 144 MHz unless one for 96 MHz stands beside them: change the clock first, then set them up. A program started over USB runs at 96 MHz ([boot.md](boot.md#state-when-a-program-starts)): until it changes the clock, a divider or a period is two thirds of the 144 MHz one, 832 in place of 1249 for the UART at 115200. The UART's rate, the timers and the printer's delay loops are right only at the clock they were written for.

### Clock gates

`CLK_GAT0` (`0x8840`) and `CLK_GAT1` (`0x8844`): **1 stops the peripheral's clock**, 0 lets it run. Open a peripheral's clock gate (clear the bit) before the first write to it.

**They are clock gates** (M): timer 1 with its bit set held its count for 10 ms and went on from
there once the bit was cleared. **What is written to a peripheral's registers while its bit is set
is lost** (M, for the registers that can be read back): a program clears the bit first.

| Bit of `CLK_GAT0` (`0x8840`) | Peripheral | Known |
|---|---|---|
| 0, 1 | **set, the CPU stops**, wherever its code is; the watchdog then resets the chip | M |
| 2, 5 | **set, code in the PSRAM stops**; code in on-chip RAM goes on, and the PSRAM works again once the bit is cleared | M |
| 4, 8 | DMA copy channel 0: with either set a copy does not end. The other two channels were not tried | M |
| 7 | compositor (display layers) | M F |
| 10–13 | timers 0–3 | M F |
| 14 | the sensors' I2C | M |
| 17 | bus to the PMIC | F |
| 19 | UART | M |
| 20 | flash SPI | M F |
| 21 | second SPI, parallel output | F |
| 22 | SD card | M F |
| 24, 30 | sound, both; 24 is the microphone's registers (M) | M F |
| 25 | screen controller | M F |
| 26 | second JPEG peripheral | M F |
| 27 | sensor input (camera interface, DVP) | M F |
| 28 | the USB controller: its registers read 0 | M |
| 29 | ADC | M F |
| 31 | JPEG peripheral | M F |

| Bit of `CLK_GAT1` (`0x8844`) | Peripheral | Known |
|---|---|---|
| 0 | USB; the controller's registers still answer with it set (M), so perhaps its transceiver | F |
| 1 | the run-length encoder at `0xd000` | M F |
| 2 | rotation engine | M F |
| 3 | flash clock | F |

Every other bit of the two was set in turn (M): the registers of the peripherals marked M, the UART,
a copy by channel 0, the pin interrupts, the interrupt controller and the free-running counter went
on as before. What these bits do, if anything, is not known. Never set bits 0, 1, 2 and 5. Timer 0's
gate must stay open: it is the clock.

#### Example: a clock gate

It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros.

```
    clrb    CLK_GAT0, CLK_GAT0_ADC  # bit 29, the ADC: open, before the first write to the ADC
    setb    CLK_GAT0, CLK_GAT0_ADC  # closed again, when the ADC is no longer used
    clrb    CLK_GAT1, CLK_GAT1_ROT  # bit 2 of the other register, the rotation engine: open
```

Run in an emulator of this camera: the two registers held what was written, and the ADC, closed,
gave no reading there.
**Run on the camera**: the same. With the gate closed bit 6 of `ADC_CON` (`0x9170`) never went up,
and `ADC_DATA` kept the result of the conversion before, on two channels: bit 29 does stop the ADC
(M).

**After a reset some gates are open** (F, from what the code that runs first does without opening them; the two registers were never read then). The BootROM never writes `CLK_GAT0` (`0x8840`), and of `CLK_GAT1` (`0x8844`) only clears bit 0, for USB; yet it reads the flash (M) and has code to read the card. So bit 20 of `CLK_GAT0` and bit 3 of `CLK_GAT1` are open, and probably bit 22. The first code of the cameras as sold talks to the PMIC without opening bit 17, which is therefore open too, but opens bit 29 before it uses the ADC. **A program should still open each gate it needs**: whatever ran before it may have closed them.

### Dividers

| Clock | Where | Formula | Known |
|---|---|---|---|
| UART | `UART0_BAUD` (`0x9084`) | CPU clock / rate − 1: for 115200, 1249 at 144 MHz, 832 at 96 MHz | F |
| I2C | `I2C0_BAUD` (`0x9090`) | CPU clock / (5 f) − 1: for 200 kHz, 143 at 144 MHz, 95 at 96 MHz | F M |
| ADC | `ADC_BAUD` (`0x9174`) | CPU clock / (2 f) − 1: for 1 MHz, 71 at 144 MHz, 47 at 96 MHz | F |
| SD card | `SD_BAUD` (`0x9888`) | CPU clock / f − 1, 8 bits: for 600 kHz, 239 at 144 MHz, 159 at 96 MHz | F M |
| Flash | `SPI0_BAUD` (`0x924c`) | CPU clock / 4 / f − 1; 5 is what is used, 6 MHz at 144 MHz, 4 MHz at 96 MHz | F M |
| Second SPI | `SPI1_BAUD` (`0x9018`) | CPU clock / (2 f) − 1 | F |
| Parallel output | `PAR_BAUD` (`0x902c`) | CPU clock / f − 1 | F |
| Screen bus | `CLK_LCDDIV` (`0x887c`) | (n − 1) << 2; 11 is this camera's, 8 works too | F M |
| Timers 1 to 3 | period, [timers.md](timers.md#a-regular-interrupt-or-a-stop-watch) | CPU clock / 128 / f − 1: for 1 kHz, 1124 at 144 MHz, 749 at 96 MHz | M F |
| Sensor | `CLK_CON1` (`0x884c`) 12:8 | 288 MHz / f − 1, with the CPU at 144 MHz; toggle bit 26 of `CLK_CON2` (`0x8850`), clear bit 5 of `CLK_CON0` (`0x8848`) | F M |
| Sound | `CLK_CON1` 27:24, `CLK_CON0` 9:8 = 0 | 2 x CPU clock / 24 MHz − 1: `b` at 144 MHz, `f` at 192 MHz | F M |

No pin was looked at with an instrument: the rates are the code's arithmetic, but for the CPU's, sound's and those that a working device confirms.

## Resets

- **The whole chip**: write `0x39` to `WDT_CON` (`0x880c`); or let the watchdog run out; or the button in its small hole. The BootROM starts, then what is in the flash. The PMIC keeps its state, so the camera stays on.
- **One peripheral**: `RST_CON0` (`0x8880`), 0 = held in reset: bit 1 second JPEG peripheral, 2 JPEG peripheral, 3 rotation engine, 4 the run-length encoder at `0xd000`. Clear, wait, set; 1 ms each time works for the JPEG peripheral (M).
  For bit 3 this is not the whole story: the cameras as sold run the rotation engine with only bit 2 ever written there (F), so either `RST_CON0` is not 0 after a reset or 0 does not hold that peripheral. Clearing and setting bit 3 before use works (M); whether it is needed is not known.
- USB transceiver: bit 16 of `CLK_CON2` (`0x8850`). Sensor clock: bit 26.

What the registers hold after a reset is not known: no program could look before the ROM.

## Watchdog

Register `WDT_CON` (`0x880c`). If it is not fed in time the chip restarts. **It is already running when a program starts**, whoever started it: the BootROM starts it with time 5, 1.8 s, and its loader feeds it until it calls the program (F; M for the loader, below). A program must feed it or stop it within 1.8 s of its entry ([boot.md](boot.md#state-when-a-program-starts)).

| Write | Effect | Known |
|---|---|---|
| `0x5500` | stops it | M |
| `0x50000` + n | starts it, or feeds it, with time n (0–7) | M |
| `0x39` | resets the chip, after 7 ms, **if the page fault that comes first finds a handler that keeps still** (below) | M |

| n | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|
| Time, seconds | 0.112 | 0.449 | 1.80 | 7.19 | 28.7 |

(M, by timer 0; each step four times the one before. 0 to 2 were not timed.) The ROM uses 5 and writes `5001d`; the low bits beyond n are not understood, and `0x50005` feeds it as well (M).

Read: 2:0 the time n, bits 4 and 3 set while it runs: `0x18` + n. After `0x5500` it reads 0, after `0x50006` `1e`, after `5001d` `1d` (M). `1d` is also what a program started by the ROM's loader finds (M), the ROM having written `5001d`.

**Before the reset comes a page fault**, vector `0x30` (inferred, from what helps). With bit 14 of `CPU_SR` (`0x0018`) set, so that the vectors are in the on-chip RAM, and the word 0 (`l.j` to itself) at `0x30`, the camera
was back on USB 1.9 s after `0x39`, every time (M). With the BootROM's handlers (bit 14 clear, as in a program started by the USB loader), or with what the bootstrap leaves at `0x30`, the same write took 2 to 5 s
longer, and once the camera hung until its reset button was pressed (M). So, before the write: interrupts off, bit 14 set, 0 at `0x30`.

### Example: the watchdog

It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros.

```
    wr      WDT_CON, WDT_CON_FEED | 5 # feed it: 1.80 s more. In every loop that may last
    wr      WDT_CON, WDT_CON_FEED | 7 # or give it 28.7 s
    wr      WDT_CON, WDT_CON_STOP   # or stop it
#   wr      WDT_CON, WDT_CON_RESET  # this one resets the chip, 7 ms later
```

Run in an emulator of this camera: after the third line a program that fed nothing ran on past 30 s;
with the first line alone it was ended 1.80 s later, and the last line, alone, ended it at once.
**Run on the camera**: stopped, the program ran on for the 20 s it was given; fed once, it was ended
after 1.792 s; the last line ended it after 7.1 ms, with the BootROM's handlers in place.

The watchdog goes on through a crash and through a long wait. It does not switch the camera off, and a program cannot tell afterwards that it was the cause.

## Analog supplies of the chip

`PWR_CON0` (`0x8868`) and `PWR_CON1` (`0x886c`) hold four outputs that a program switches, three of them with a level that is known: probably small regulators (LDOs) (I). They are called **supply outputs** 0 to 3 in these pages.

| Supply output | Bits | On this camera |
|---|---|---|
| 0 | `PWR_CON0` (`0x8868`) 5 on, 4:0 level (`0x10`) | supply of the image sensors. **525 ms** before the first word to a sensor works (M, Julien Dorra, on a camera of this model); the least is unknown |
| 1 | `PWR_CON0` 12 on, 11:7 level (`0x14`) | power-down line of the selfie sensor |
| 2 | `PWR_CON1` (`0x886c`) 10, `PWR_CON3` (`0x8874`) 8 | reset line of the screen |
| 3 | `PWR_CON0` 15 on, 14:13 level (2) | reference of the ADC's channel 11 |

(F, M.) What voltage a level gives was not measured. 20:16 of `PWR_CON0` (`0x8868`) is a trim, to be taken from the third factory word (below). Bits 14:13, 27:23 and 22 are also written once at the very start: [ram.md](ram.md#before-it-clocks).

## Factory words

Three words set for each chip, probably in fuses (eFuse, or another one-time programmable memory, OTP) (I): nothing read or measured shows which kind of memory holds them. The ROM reads them at every start and keeps them in on-chip RAM (F, `0x1039d0`):

| Word | The ROM's copy | Use |
|---|---|---|
| first | `0x4fa4`, already XORed with `5e0651f1` | the flash key of the start-up ([spi-flash.md](spi-flash.md#the-key)) |
| second | `0x4fa8` | bits 6:0 = c: **the battery's reference is c + 737**, or 800 if c is 0 ([../camera/power.md](../camera/power.md#battery)) |
| third | `0x4fac` | bits 28:24 = t: if t is not 0, write it to bits 20:16 of `PWR_CON0` (`0x8868`). Bit 0: one more bit to set in the USB transceiver ([usb.md](usb.md)). The rest trims the PMIC's oscillator, for a board without the 32768 Hz one |

How the ROM reads them: `FACT_BAUD` (`0x9948`) = 10; clear bit 2, then bit 1, of `FACT_CON` (`0x9944`); set bit 0; three times: write 0 to `FACT_DATA` (`0x9940`), wait for bit 3 of `FACT_CON`, read `FACT_DATA`; clear bit 0. **Before it enters any program
the ROM sets bit 9 of `FACT_CON`** (F), a lock: **read again by
a program, the three words are 0** (M; bit 3 of `FACT_CON` is up all the same). So take them from
the ROM's copies, which stay until something writes over the top of the on-chip RAM: read them first
thing, and keep them.

They differ from camera to camera (M, read from those copies, on two):

| | First | Second | Third |
|---|---|---|---|
| one camera | `0x00000000` | `0x00000043`: the battery's reference is 737 + 67 = 804 | `ce000000`: trim `e` |
| another | `0x00000000` | `0x00000041`: 802 | `d1000000`: trim `11` |

The first gives a key the plain constant `5e0651f1`, as if it was never set (I).

## Using less power

Nothing here was measured; no current is known for any state.

- Turn the backlight and the lamp (torch) off, the sensors (power-down lines), the sound's analog stage.
- Close the clock gates of what is not used, and switch supply outputs 1 and 0 off.
- 96 MHz in place of 144.
- No sleep instruction is known ([cpu.md](cpu.md#waiting-and-using-less-power)).
- To wait for hours: switch the camera off and let the clock's alarm turn it on ([../camera/power.md](../camera/power.md#the-clock)).

**Sources.** [The watchdog and supplies on the other cameras](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/watchdog-power.md), by [matu6968](https://github.com/matu6968/appotech-sdk); [the clock and the cache, measured](../../../re/cpu.md); [the code that sets the clocks in the cameras as sold](../../../re/bootstrap.md).
