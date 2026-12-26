# SD card controller

Runs on the camera with one data line, reading and writing (M). Rates and cards were studied on other cameras (O).

**On this camera the other three data lines are on the motor's pins** (PA3, PE10, PE11): **one line only**, and never set bit 2 of `0x9880`. No pin says whether a card is in or whether its lock is set.

## Registers

`0x9880`, control and state:

| Bit | Written | Read |
|---|---|---|
| 0 | controller on | |
| 1 | 1: send, or watch whether the card is busy; 0: receive | |
| 2 | four data lines | |
| 3, 31 | high speed | |
| 6 | set at the set-up | |
| 11 | | error in the answer to the change of speed |
| 13:12 | cleared at the set-up | |
| 15 | | data transfer done |
| 16 | | data error (check sum) |
| 17 | | command done |
| 19 | | the card did not reply |
| 20 | | the card is ready (with bit 1 set) |
| 22:21 | | after a sector sent: 2 taken. No meaning after a reading |

`0x9884`, events: writing the low bits **sends the command**: 1 with a short reply, 2 without, 3 with a long one, 5 with a short one and a wait while the card is busy. Bit 4 starts the receiving of data. Bits 15 and 17, written 1, acknowledge "data done" and "command done".
Clear only the one meant, by writing 0 for the other.

| Register | Meaning |
|---|---|
| `0x9888` | divider, 8 bits: 144 MHz / f − 1. 255 is 562 kHz, 239 600 kHz, 5 24 MHz, 2 48 MHz |
| `0x988c` | address of long replies, in on-chip RAM: `2000` |
| `0x9890`, `0x9894` | DMA address; bytes. 0 bytes at the end of a transfer |
| `0x9898` | command number + `40` |
| `0x989c` | argument; then the short reply |

## Set-up

Clear bit 22 of `0x8840`; set bit 12 of `0x9280`, bit 16 of `0x8344`; PA0–PA2: set in `0x8100`, pull-ups; PA2 output, PA1 input; `0x9880` = 0, then `42`; `0x9888`; `0x9884` = 0; bit 0 of `0x9880`. PA2 must be a low output (O).

Then the card, as the SD specification has it (G, M): commands 0, 8 (`1aa`), 55 + 41 until bit 31 of the reply, 2, 3, 9, 7, 16 (512), and 6 for high speed; at most 562 kHz until then.

Divider 239, 600 kHz, over the 400 kHz of the specification, also works for identifying (F, in the cameras as sold).

## A command

1. `0x9898` = number + `40`; `0x989c` = argument.
2. Acknowledge bit 17. `0x988c` = `2000`.
3. Write the kind of reply to `0x9884`: it goes.
4. Wait for bit 17 of `0x9880`; read the reply in `0x989c`; acknowledge. Bit 19 set: no reply.

## Reading sectors

1. Drop the buffer's cache lines. `0x9890` = address, acknowledge bit 15, `0x9894` = 512, set bit 4 of `0x9884`, clear bit 1 of `0x9880`.
2. Then the command: 17 for one, 18 for many.
3. Wait for bit 15 of `0x9880`, acknowledge; bit 16: error.
4. For each further sector of 18 do step 1 again **at once**: the card starts the next one a microsecond after the last, and one missed costs twice the time (O). At the end command 12.

Writing (24, 25) goes the other way round: command first, then the DMA, then wait for bit 15, look at 22:21, then set bit 1 and wait for bit 20 while the card programs. The end of a long write may take 207 ms (M).

## Rates

Bus at 48 MHz on one line: 6 MB/s. Seen on another camera with a 2 GB card: 5.3 MB/s reading many sectors, 0.8 MB/s single ones at random, 1.2 to 1.9 MB/s writing in one go, 0.26 MB/s with a command for each sector (O). On this camera: in use, not measured with care.

## Traps

- Cards up to 2 GB count in bytes, larger ones in sectors: bit 30 of the reply to command 41 (G).
- A card pulled out answers nothing: bit 19, or no end; every wait needs a limit.
- A camera that still has its original firmware erases its flash when it finds a certain file on the card: [../camera/board.md](../camera/board.md#what-must-not-be-done).

**Sources.** [The controller on the other cameras](../../../re/soc/sd.md), [writing](../../../re/soc/sd-write.md); [the card's pins on this camera](../../../re/sd-pins.md).
