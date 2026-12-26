# I2C

Two controllers of the same layout. The first speaks to the image sensors and works on the camera (M); the second was only read in code (F).

| First | Second | Meaning |
|---|---|---|
| `0x9090` | `0x90cc` | divider: 144 MHz / (5 f) − 1; 143 for 200 kHz |
| `0x9094` | `0x90d0` | control: bit 7 on |
| `0x9098` | `0x90d4` | byte received |
| `0x909c` | `0x90d8` | byte to send |
| `0x90a0` | `0x90dc` | command: `80` start; `10` send; `20` receive; `8` answer with "no more"; `40` stop; `1` acknowledge the end |
| `0x90a4` | `0x90e0` | status: bit 0 done; bit 7 the other side did not acknowledge |
| `0x8348` 2:0 = 3 | `0x8348` 5:3 = 7 | pins PD13 clock, PD15 data; PD0, PD1 |

**To set the first up** (M): for PD13 and PD15 (mask `a000`) set the bits in `0x838c`, `0x810c` and the level `0x800c`; PD13 an output, PD15 an input (`0x804c`); pull-ups on (`0x808c`), pull-downs off (`0x80cc`);
`0x8348` bits 2:0 = 3; `0x9090` = 143; set bit 7 of `0x9094`.

**Write a register of a device**: command `80`; for each of address, register, value: write the byte to `0x909c`, set bit 4 of the command register, wait for bit 0 of the status, set bit 0 of the command register, look at bit 7 of the status; command `40`, wait.

**Read one**: start, address, register, stop; start, address + 1; set `28`, wait, read `0x9098`; stop. The stop between the two halves is what was seen to work (M); a repeated start was not tried.

Give every wait an end: with no device, or no pull-up on the clock, the status bit may never come. 3 ms is ample at 200 kHz (M).

**Never use the second one on this camera**: PD0 is a phase of the paper motor and PD1 a sensor's power-down line.

**Sources.** [Where the routines are in the original firmware](../../../re/reference-sources.md); [the sensors' bus](../../../re/sensor/notes.md).
