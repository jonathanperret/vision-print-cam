# I2C

Two controllers of the same layout. The first speaks to the image sensors and works on the camera (M); the second was only read in code (F).

| First | Second | Meaning |
|---|---|---|
| `I2C0_BAUD` (`0x9090`) | `I2C1_BAUD` (`0x90cc`) | divider: CPU clock / (5 f) − 1. For 200 kHz: 143 at 144 MHz, 95 at 96 MHz (I for 96, by the formula) |
| `I2C0_CON` (`0x9094`) | `I2C1_CON` (`0x90d0`) | control: bit 7 on |
| `I2C0_RDATA` (`0x9098`) | `I2C1_RDATA` (`0x90d4`) | byte received |
| `I2C0_WDATA` (`0x909c`) | `I2C1_WDATA` (`0x90d8`) | byte to send |
| `I2C0_CMD` (`0x90a0`) | `I2C1_CMD` (`0x90dc`) | command: `0x80` start; `0x10` send; `0x20` receive; `8` answer with "no more" (NACK); `0x40` stop; `1` acknowledge the end |
| `I2C0_STA` (`0x90a4`) | `I2C1_STA` (`0x90e0`) | status: bit 0 done; bit 7 the other side did not acknowledge (NACK) |
| `PMUX_CON2` (`0x8348`) 2:0 = 3 | `PMUX_CON2` 5:3 = 7 | pins PD13 clock, PD15 data; PD0, PD1 |

The first one's clock gate is bit 14 of `CLK_GAT0` (`0x8840`) (M: with it set the divider takes no
value); a program finds it open unless something closed it.

**To set the first up** (M): for PD13 and PD15 (mask `a000`) set the bits in `GPIOD_USE` (`0x838c`), `GPIOD_FEN` (`0x810c`) and the level `GPIOD` (`0x800c`); PD13 an output, PD15 an input (`GPIOD_DIR`, `0x804c`); pull-ups on (`GPIOD_PU`, `0x808c`), pull-downs off (`GPIOD_PD`, `0x80cc`);
`PMUX_CON2` (`0x8348`) bits 2:0 = 3; `I2C0_BAUD` (`0x9090`) = 143; set bit 7 of `I2C0_CON` (`0x9094`). PD15, the data line, is marked an input although both sides drive it: these are the values the cameras as sold write (F), and once the pin is the peripheral's the peripheral drives it when it has to, whatever the direction bit says (I, from its working so, M).

**The four steps** (F, M). Only three of them end with "done", bit 0 of the status:

| Step | What to write | Then |
|---|---|---|
| start | `0x80` to the command register | **nothing: no "done" follows a start**, and bit 0 of the status does not come. Go straight on to the first byte; a wait here never ends |
| send a byte | the byte to `I2C0_WDATA` (`0x909c`); set bit 4 of the command register (read, set, write) | wait for bit 0 of the status; set bit 0 of the command register to acknowledge it; bit 7 of the status set: nobody answered the byte |
| receive a byte | set bits 5 and 3 of the command register (`0x28`: receive, and answer "no more") | wait for bit 0 of the status; set bit 0 of the command register; the byte is in `I2C0_RDATA` (`0x9098`) |
| stop | `0x40` to the command register | wait for bit 0 of the status; set bit 0 of the command register |

**Write a register of a device**: start; send the address, the register, the value; stop.

**Read one**: start; send the address; send the register; stop; start; send the address + 1; receive; stop. The stop between the two halves is what was seen to work (M); a repeated start was not tried. Receiving several
bytes in a row (`0x20` without the `8` for all but the last) was not tried either.

Give every wait of the three steps that have one an end: with no device, or no pull-up on the clock, the status bit may never come. 3 ms is ample at 200 kHz (M).

## Example

The first controller set up, a register of a device written, and one read. The device is this camera's image sensor (`0x42`), [powered and chosen](../camera/sensors.md#start) before. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it.

```
    setb    GPIOD_USE, 0xa000        # PD13 and PD15: in use, the peripheral's, level high
    setb    GPIOD_FEN, 0xa000
    setb    GPIOD, 0xa000
    clrb    GPIOD_DIR, 0x2000       # PD13 an output
    setb    GPIOD_DIR, 0x8000       # PD15 an input
    setb    GPIOD_PU, 0xa000        # pull-ups on, pull-downs off
    clrb    GPIOD_PD, 0xa000
    field   PMUX_CON2, PMUX_CON2_I2C0, PMUX_CON2_I2C0_PD13_15 # pin mux 18 = 3
    wr      I2C0_BAUD, 143          # divider: 144,000,000 / (5 x 200,000) - 1
    setb    I2C0_CON, I2C0_CON_EN   # on

    .macro  send byte
    l.addi  r3, r0, \byte
    l.jal   i2c_send
    .endm
    wr      I2C0_CMD, I2C0_CMD_START # write register fd = 0: start (no wait after a start),
    send    0x42                    # the address,
    send    0xfd                    # the register,
    send    0x00                    # the value,
    l.jal   i2c_stop                # stop

    wr      I2C0_CMD, I2C0_CMD_START # read register 1: start, the address, the register, stop;
    send    0x42
    send    0x01
    l.jal   i2c_stop
    wr      I2C0_CMD, I2C0_CMD_START # start, the address + 1,
    send    0x43
    setb    I2C0_CMD, I2C0_CMD_NACK | I2C0_CMD_RECV # receive, and answer "no more",
    l.jal   i2c_done
    l.mfspr r5, r0, I2C0_RDATA      # the byte, to r5,
    l.jal   i2c_stop                # stop
    l.j     i2c_end

i2c_send:                           # the byte in r3
    l.mtspr r0, r3, I2C0_WDATA
    l.mfspr r3, r0, I2C0_CMD
    l.ori   r3, r3, I2C0_CMD_SEND
    l.mtspr r0, r3, I2C0_CMD
i2c_done:                           # wait for "done"; give this wait an end, 3 ms
    l.mfspr r3, r0, I2C0_STA
    l.andi  r3, r3, I2C0_STA_DONE   # here bit 7 of I2C0_STA says: nobody answered
    l.sfeqi r3, 0
    l.bf    i2c_done
    l.mfspr r3, r0, I2C0_CMD        # acknowledge it
    l.ori   r3, r3, I2C0_CMD_ACK
    l.mtspr r0, r3, I2C0_CMD
    l.jr    r9
i2c_stop:
    l.addi  r3, r0, 0x40
    l.mtspr r0, r3, I2C0_CMD
    l.j     i2c_done
i2c_end:
```

Run in an emulator of this camera, with a model of the sensor on the bus: r5 was `0x39`, the
sensor's ID, and the log had no complaint. The emulator does not look at the divider.
**Run on the camera**, inside [the example of the sensors](../camera/sensors.md#example), with a
sensor started: `0x39`. With no sensor started the reading is `0xff`.

**Never use the second one on this camera**: PD0 is a phase of the paper motor and PD1 a sensor's power-down line.

**Sources.** [Where the routines are in the original firmware](../../../re/reference-sources.md); [the sensors' bus](../../../re/sensor/notes.md).
