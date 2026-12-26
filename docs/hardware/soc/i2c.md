# I2C

Two controllers of the same layout. The first speaks to the image sensors and works on the camera (M); the second was only read in code (F).

| First | Second | Meaning |
|---|---|---|
| `0x9090` | `0x90cc` | divider: CPU clock / (5 f) − 1. For 200 kHz: 143 at 144 MHz, 95 at 96 MHz (I for 96, by the formula) |
| `0x9094` | `0x90d0` | control: bit 7 on |
| `0x9098` | `0x90d4` | byte received |
| `0x909c` | `0x90d8` | byte to send |
| `0x90a0` | `0x90dc` | command: `0x80` start; `0x10` send; `0x20` receive; `8` answer with "no more" (NACK); `0x40` stop; `1` acknowledge the end |
| `0x90a4` | `0x90e0` | status: bit 0 done; bit 7 the other side did not acknowledge (NACK) |
| `0x8348` 2:0 = 3 | `0x8348` 5:3 = 7 | pins PD13 clock, PD15 data; PD0, PD1 |

**To set the first up** (M): for PD13 and PD15 (mask `a000`) set the bits in `0x838c`, `0x810c` and the level `0x800c`; PD13 an output, PD15 an input (`0x804c`); pull-ups on (`0x808c`), pull-downs off (`0x80cc`);
`0x8348` bits 2:0 = 3; `0x9090` = 143; set bit 7 of `0x9094`. PD15, the data line, is marked an input although both sides drive it: these are the values the cameras as sold write (F), and once the pin is the peripheral's the peripheral drives it when it has to, whatever the direction bit says (I, from its working so, M).

**The four steps** (F, M). Only three of them end with "done", bit 0 of the status:

| Step | What to write | Then |
|---|---|---|
| start | `0x80` to the command register | **nothing: no "done" follows a start**, and bit 0 of the status does not come. Go straight on to the first byte; a wait here never ends |
| send a byte | the byte to `0x909c`; set bit 4 of the command register (read, set, write) | wait for bit 0 of the status; set bit 0 of the command register to acknowledge it; bit 7 of the status set: nobody answered the byte |
| receive a byte | set bits 5 and 3 of the command register (`0x28`: receive, and answer "no more") | wait for bit 0 of the status; set bit 0 of the command register; the byte is in `0x9098` |
| stop | `0x40` to the command register | wait for bit 0 of the status; set bit 0 of the command register |

**Write a register of a device**: start; send the address, the register, the value; stop.

**Read one**: start; send the address; send the register; stop; start; send the address + 1; receive; stop. The stop between the two halves is what was seen to work (M); a repeated start was not tried. Receiving several
bytes in a row (`0x20` without the `8` for all but the last) was not tried either.

Give every wait of the three steps that have one an end: with no device, or no pull-up on the clock, the status bit may never come. 3 ms is ample at 200 kHz (M).

**Never use the second one on this camera**: PD0 is a phase of the paper motor and PD1 a sensor's power-down line.

**Sources.** [Where the routines are in the original firmware](../../../re/reference-sources.md); [the sensors' bus](../../../re/sensor/notes.md).
