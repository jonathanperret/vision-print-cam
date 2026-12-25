# I2C

Two controllers of the same layout. The first speaks to the image sensors and works on the camera (M, [sensor.rs](../../../rust-sdk/apx/src/sensor.rs)); stock `0x0202b588`–`0x0202b7d4` (F).

| First | Second | Meaning |
|---|---|---|
| `0x9090` | `0x90cc` | divider: 144 MHz / (5 f) − 1; 143 for 200 kHz |
| `0x9094` | `0x90d0` | control: bit 7 on |
| `0x9098` | `0x90d4` | byte received |
| `0x909c` | `0x90d8` | byte to send |
| `0x90a0` | `0x90dc` | command: `80` start; `10` send; `20` receive; `8` answer with "no more"; `40` stop; `1` acknowledge the end |
| `0x90a4` | `0x90e0` | status: bit 0 done; bit 7 the other side did not acknowledge |
| `0x8348` 2:0 = 3 | `0x8348` 5:3 = 7 | pins PD13 clock, PD15 data; PD0, PD1 |

The pins need `0x8380`, `0x8100`, pull-ups, clock as output, data as input: see `bus_setup`.

**Write a register of a device**: command `80`; for each of address, register, value: write the byte to `0x909c`, set bit 4 of the command register, wait for bit 0 of the status, set bit 0 of the command register, look at bit 7 of the status; command `40`, wait.

**Read one**: start, address, register, stop; start, address + 1; set `28`, wait, read `0x9098`; stop. The stop between the two halves is how the stock firmware does it.

The stock firmware's waits have no end: with no device or no pull-up on the clock they could hang. Ours stop after 3 ms.

**Never use the second one on this camera**: PD0 is a phase of the paper motor. The stock firmware has the routine and is not seen to call it with that bus.
