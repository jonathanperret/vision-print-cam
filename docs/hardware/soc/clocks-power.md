# Clocks, resets, supplies, watchdog

Registers `0x8804` to `0x88dc`; one line for each in [registers.md](registers.md). The supplies of the board (what keeps the camera on, the backlight) are in the power chip: [../camera/power.md](../camera/power.md).

## Clocks

| Source | Rate | Goes to | Known |
|---|---|---|---|
| Oscillator | 32768 Hz | timer 0, PLLs | M: `0x9804` counts at this rate; its precision was not measured |
| PLL1 | 144 or 96 MHz | CPU, and most blocks through their dividers | M |
| PLL2 | `0x8864` = `0bebc200` = 200,000,000 | the RAM chip? | F, I |
| 288 MHz | 2 x 144 | sensor clock (`0x884c` 12:8) | F |

PLL1's rate register holds twice its frequency in Hz: `112a8800` = 288,000,000 for 144 MHz, `0b71b000` = 192,000,000 for 96 MHz. By the same rule PLL2 runs at 100 MHz (I). Other values were not tried.

### PLL1, the CPU's clock

| | `0x885c` | `0x8858` | Set by |
|---|---|---|---|
| 144 MHz | `112a8800` | `1123` | stock bootstrap, our programs |
| 96 MHz | `0b71b000` | `1623` | BootROM's USB loader |
| 144 MHz, other reference | `04650000` | `1163` | the bootstrap's other branch (I) |

**The RAM chip does not answer while the clock changes.** The two writes and a wait of 500 loops must sit in one line of the instruction cache, or on chip:

```
    l.movhi r5, 0x112a
    l.ori   r5, r5, 0x8800
    l.addi  r6, r0, 0x1123
    .balignl 32, 0x15000000    # l.nop
1:  l.mtspr r0, r5, 0x885c     # 28 bytes from here on
    l.mtspr r0, r6, 0x8858
    l.addi  r4, r0, 500
2:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    2b
    l.nop
    l.jr    r9
```

(M, [clock.rs](../../../rust-sdk/jt5295/src/clock.rs), which also makes sure that the block is whole.) Before it: timer 0 must run (`0x9800` = `721`, `0x9808` = `3fff`), and USB be detached: changed under a live link, USB could not send in 9 starts of 100 (M).

Blocks count their dividers from 144 MHz: change the clock first, then set them up. After it, the UART's rate, the timers and the printer's delay loops are right only at the clock they were written for.

### Clock gates

`0x8840` and `0x8844`: **1 stops the block's clock**. A block whose clock is stopped does not react; open its gate before the first write (stock `0x02027730`).

| Bit of `0x8840` | Block | | Bit of `0x8840` | Block |
|---|---|---|---|---|
| 7 | compositor | | 25 | screen controller |
| 10–13 | timers 0–3 | | 26 | second JPEG block |
| 17 | bus to the power chip | | 27 | sensor input |
| 20 | flash SPI | | 29 | ADC |
| 21 | second SPI, parallel output | | 31 | JPEG block |
| 22 | SD card | | 24, 30 | sound, both |

| Bit of `0x8844` | Block |
|---|---|
| 0 | USB |
| 1 | the block at `0xd000` |
| 2 | rotation engine |
| 3 | flash clock |

(F.) The other bits are unknown. Timer 0's gate must stay open: it is the clock.

### Dividers

| Clock | Where | Formula | Known |
|---|---|---|---|
| UART | `0x9084` | 144 MHz / rate − 1 | F |
| I2C | `0x9090` | 144 MHz / (5 f) − 1 | F M |
| ADC | `0x9174` | 144 MHz / (2 f) − 1 | F |
| SD card | `0x9888` | 144 MHz / f − 1, 8 bits | F M |
| Flash | `0x924c` | 36 MHz / f − 1 in the stock code | F |
| Second SPI | `0x9018` | 144 MHz / (2 f) − 1 | F |
| Parallel output | `0x902c` | 144 MHz / f − 1 | F |
| Screen bus | `0x887c` | (n − 1) << 2 | F |
| Sensor | `0x884c` 12:8 | 288 MHz / f − 1; toggle bit 26 of `0x8850`, clear bit 5 of `0x8848` | F M |
| Sound | `0x884c` 27:24 = `b`, `0x8848` 9:8 = 0 | | F M |

No pin was looked at with an instrument: the rates are the code's arithmetic, but for the CPU's, sound's and those that a working device confirms.

## Resets

- **The whole chip**: write `39` to `0x880c`; or let the watchdog run out; or the button in its small hole. The BootROM starts, then what is in the flash. The power chip keeps its state, so the camera stays on.
- **One block**: `0x8880`, 0 = held in reset: bit 1 second JPEG block, 2 JPEG block, 3 rotation engine, 4 the block at `0xd000`. Clear, wait a moment, set (stock `0x0202778c`; `0x02031164`). Our JPEG driver waits 1 ms each time.
- USB transceiver: bit 16 of `0x8850`. Sensor clock: bit 26.

What the registers hold after a reset is not known: no program could look before the ROM.

## Watchdog

Register `0x880c`. If it is not fed in time the chip restarts.

| Write | Effect | Known |
|---|---|---|
| `5500` | stops it | M |
| `50000` + n | starts it, or feeds it, with time n (0–7) | M |
| `39` | resets the chip at once | M |

| n | 4 | 5 | 6 | 7 |
|---|---|---|---|---|
| Time, seconds | 0.46 | 1.82 | 7.31 | 29.1 |

(O: measured on another camera, [watchdog-power.md](../../../re/soc/watchdog-power.md); each step four times the one before. 0 to 3 are shorter, not timed.) The stock firmware uses 6, the ROM 5 (`5001d`), our library 5, fed by `service::poll`.

Read: 2:0 the time, bit 4 it runs. The value `1d` was read here whatever had been written (M), so do not rely on it.

The watchdog goes on through a crash and through a long wait of ours. It does not switch the camera off, and a program cannot tell afterwards that it was the cause.

## Analog supplies of the chip

`0x8868` and `0x886c` hold small regulators, "selectors" in our notes after the first argument of the stock routine `0x020275f0`.

| Selector | Bits | On this camera |
|---|---|---|
| 0 | `0x8868` 5 on, 4:0 level (`10`, for the sensor ID 39 `0e`) | supply of the image sensors. **525 ms** before the first word to a sensor works (Julien Dorra, on a 211646); the least is unknown |
| 1 | `0x8868` 12 on, 11:7 level (`14`) | power-down line of the selfie sensor |
| 2 | `0x886c` 10, `0x8874` 8 | reset line of the screen |
| 3 | `0x8868` 15 on, 14:13 level (2) | reference of the ADC's channel 11 |

(F, M.) What voltage a level gives was not measured. 20:16 of `0x8868` is a trim that the bootstrap takes from the third factory word.

**Factory words.** The ROM reads three words through `0x9940`–`0x9948` and keeps them at `0x4fa4`, `0x4fa8`, `0x4fac` (F, `0x1039d0`). The first, XORed with `5e0651f1`, becomes the flash key of the start-up; bits 6:0 of the second, + 737, the calibration of the battery's reference (800 if they are 0);
28:24 of the third the trim. Probably fuses, set for each chip (I).
On one camera (M, 2026-12-25, read from those copies; the first is kept already XORed): `00000000`, `00000043`, `ce000000`. So the first gives a key the plain constant `5e0651f1`, as if it was never set (I), the battery's calibration is 737 + 67 = 804, and the trim is `e`. Another camera's were not read.

## Using less power

Nothing here was measured; no current is known for any state.

- Turn the backlight and the lamp off, the sensors (power-down lines), the sound's analog stage.
- Close the clock gates of what is not used, as the stock firmware does before it goes off (`0x02027ba8`: 27, 26, 31, 25, 29, 24, 30, 7, 22, 20, then selectors 1 and 0).
- 96 MHz in place of 144.
- No sleep instruction is known ([cpu.md](cpu.md#waiting-and-using-less-power)).
- To wait for hours: switch the camera off and let the clock's alarm turn it on ([../camera/power.md](../camera/power.md#the-clock)).
