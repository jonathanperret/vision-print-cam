# Sensor input

A camera interface (DVP, digital video port). The peripheral at `0xb000`–`0xb1e8` takes the 8-bit bus of an image sensor and writes pictures to the RAM by itself, scaled if wanted. The scaled path works on the camera as described (M); the rest was read in code (F). The two sensors, how they
are powered, chosen and set: [../camera/sensors.md](../camera/sensors.md).

## Paths

```
sensor --> window --+--> raw picture (0xb040.., 0xb050..)          not tried
                    +--> scaler --+--> RAM, NV21 (0xb060, 0xb064)
                                  +--> second JPEG peripheral (bits 19, 20 of 0xb018)
```

- **Scaled picture**: NV21, any even size up to the sensor's as far as we tried (640 x 480 and 320 x 240, M). This is what a live view and a photo use.
- **Raw picture**: the sensor's bytes as they come, two sets of registers for two buffers (F).
- **To the JPEG peripheral**: a way to make films in which the pictures do not pass through the CPU ([jpeg.md](jpeg.md#second-jpeg-peripheral)) (F, not tried).

## Start

Before it: the sensor powered and set, its clock running, its pins set up ([../camera/sensors.md](../camera/sensors.md#pins-and-clock)).

| Step | Write |
|---|---|
| 1 | open clock gate 27 of `CLK_GAT0` (`0x8840`); `DVP_CON` (`0xb000`) = 0 |
| 2 | `DVP_CON` = `0x286` (hexadecimal, as every value in code font) for this camera's sensors: type 3 (field 7:6 = 2), byte order 2 (9:8), polarities 1 and 1 (bits 2, 1) |
| 3 | `DVP_SIZE` (`0xb01c`) = `01df027f`: 480 lines and 640 columns, less one; `DVP_IE` (`0xb014`) = `8002f818` |
| 4 | scaler: `DVP_SCAX` (`0xb030`) = 640 << 16, `DVP_SCAY` (`0xb034`) = 480 << 16 (the part to scale: end, start); bit 17 of `DVP_PARTS` (`0xb004`); `DVP_SCASIZE` (`0xb180`) = h << 16, w, where **w and h are the width and height of the scaled picture** wanted in RAM (320 and 240 for a live view); `DVP_XSCALE` (`0xb184`) = (640 << 16) / (w / 2), `DVP_YSCALE` (`0xb188`) = (480 << 16) / (h / 2); 24 filter words from `DVP_COEF0` (`0xb18c`) |
| 5 | `DVP_STRIDE` (`0xb068`) = bytes from line to line (the stride); bit 22 of `DVP_PARTS` |
| 6 | bit 19 of `DVP_UPD` (`0xb008`): take the settings. Clear bit 17 and set bit 21 of `DVP_XFER` (`0xb018`) |
| 7 | `DVP_YADR` (`0xb060`), `DVP_UVADR` (`0xb064`) = where to. The cameras as sold wait here until bit 19 of `DVP_UPD` is 0, at most 60 ms (F): **it stays 1 until step 9**, so at a first start that wait runs its 60 ms, and it can be left out (M) |
| 8 | `DVP_PND` (`0xb00c`) = `5a` (acknowledges old events); OR `8008005a` into `DVP_IE`, keeping its other bits; set bit 18 of `DVP_XFER` |
| 9 | bit 31 of `DVP_IE` and bit 0 of `DVP_CON`: it runs |

The 24 filter words of step 4, to `DVP_COEF0` (`0xb18c`), `DVP_COEF1` (`0xb190`), … `DVP_COEF23` (`0xb1e8`) (F: the values the cameras as sold write; M: the pictures are right with them, at both sizes; how they are made was not worked out):

```
2113fefe 01fefe13 2010fdff 01fdff17 220cfcff 01fc001a 1f09fc00 00fc031d
2006fc00 00fc061c 1d03fc00 00fc091f 1a00fc01 fffc0c22 17fffd01 fffd1020
fe112011 ff141f0e 00171f0a 02191e07 051b1b05 071e1902 0a1f1700 0e1f14ff
```

For each picture: wait for bit 1 of `DVP_PND` (`0xb00c`); write what was read back to `DVP_PND`; invalidate the picture's cache lines; set `DVP_YADR` (`0xb060`) and `DVP_UVADR` (`0xb064`) for the next one, then bit 18 of `DVP_XFER` (`0xb018`). If the bit is not set in time, that frame is lost and the next is taken.

**Zoom**: another part of the sensor's picture, the size in RAM staying as it is (F: how the cameras as sold zoom; M: 640 x 480 pictures at 1.8 and 4.0 times, the middle of the sensor's picture where it should be). Between two pictures, before the next one's bit 18: `DVP_SCAX` = (x + columns) << 16 | x,
`DVP_SCAY` = (y + lines) << 16 | y, `DVP_SCASIZE` as it was, `DVP_XSCALE` = (columns << 16) / (w / 2), `DVP_YSCALE` = (lines << 16) / (h / 2), then bit 19 of `DVP_UPD`. The two scales act at once and the part only when that bit is taken: without it the picture zooms on the top left corner (M).

The CPU's cache does not see the peripheral's writes. Buffers are on multiples of 32, so are the lines' lengths.

## Example

The start, and one picture of 320 x 240 to `0x02100000`. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros; and the sensor powered, set and sending, its clock and pins set up ([the example of camera/sensors.md](../camera/sensors.md#example)).

```
    .equ    LUMA,   0x02100000              # 320 x 240 bytes of brightness
    .equ    CHROMA, LUMA + 320 * 240        # then 320 x 120 of colour
    clrb    CLK_GAT0, CLK_GAT0_DVP          # 1: clock gate 27
    wr      DVP_CON, 0
    wr      DVP_CON, 0x286                  # 2
    wr      DVP_SIZE, 0x01df027f            # 3
    wr      DVP_IE, 0x8002f818
    wr      DVP_SCAX, 640 << 16             # 4: the scaler
    wr      DVP_SCAY, 480 << 16
    setb    DVP_PARTS, DVP_PARTS_SCALER     #    bit 17
    wr      DVP_SCASIZE, 240 << 16 | 320    #    h << 16, w
    wr      DVP_XSCALE, (640 << 16) / (320 / 2)
    wr      DVP_YSCALE, (480 << 16) / (240 / 2)
    li      r5, DVP_COEF0                   #    the 24 filter words
    li      r6, DVP_COEF23
    la      r7, capture_filter
1:  l.lwz   r3, 0(r7)
    l.mtspr r5, r3, 0
    l.addi  r7, r7, 4
    l.addi  r5, r5, 4
    l.sfleu r5, r6
    l.bf    1b
    wr      DVP_STRIDE, 320                 # 5: bytes from line to line
    setb    DVP_PARTS, 0x00400000           #    bit 22
    setb    DVP_UPD, DVP_UPD_TAKE           # 6: bit 19
    clrb    DVP_XFER, 0x00020000
    setb    DVP_XFER, DVP_XFER_SCALEDONCE
#   here: invalidate the picture's cache lines (cpu.md, "Caches and DMA")
    wr      DVP_YADR, LUMA                  # 7
    wr      DVP_UVADR, CHROMA
    wr      DVP_PND, 0x5a                   # 8
    setb    DVP_IE, 0x8008005a
    setb    DVP_XFER, DVP_XFER_SCALED       #    bit 18
    setb    DVP_IE, DVP_IE_ALL              # 9
    setb    DVP_CON, DVP_CON_EN

2:  l.mfspr r3, r0, DVP_PND                 # a picture: wait for bit 1; give this wait an end too
    l.andi  r4, r3, DVP_PND_SCALED
    l.sfeqi r4, 0
    l.bf    2b
    l.mtspr r0, r3, DVP_PND                 # acknowledge what was read
#   here: invalidate the picture's cache lines again, then look at the picture.
#   For the next one: DVP_YADR, DVP_UVADR, then setb DVP_XFER, 0x00040000
    l.j     captured
capture_filter:
    .word   0x2113fefe, 0x01fefe13, 0x2010fdff, 0x01fdff17, 0x220cfcff, 0x01fc001a, 0x1f09fc00, 0x00fc031d
    .word   0x2006fc00, 0x00fc061c, 0x1d03fc00, 0x00fc091f, 0x1a00fc01, 0xfffc0c22, 0x17fffd01, 0xfffd1020
    .word   0xfe112011, 0xff141f0e, 0x00171f0a, 0x02191e07, 0x051b1b05, 0x071e1902, 0x0a1f1700, 0x0e1f14ff
captured:
```

Run in an emulator of this camera, after the example of the sensors, with models of the sensor and
of this peripheral that are its author's guess: the scene given to the model was in the RAM at 320 x
240, and the log had no complaint.
**Run on the camera**, after the example of the sensors: a sharp and upright picture of the room at
320 x 240.

## Events: `0xb00c`

| Bit | Event | Known |
|---|---|---|
| 0 | raw picture done | F |
| 1 | scaled picture done | M |
| 3 | start of a frame | F I |
| 4 | an error of the input | F I |
| 6 | an error of the scaled output | F I |
| 5, 8, 11, 17, 18, 19 (`e0970` with the two above) | errors | F, ? each |
| 15:14 | not known | ? |

`DVP_IE` (`0xb014`) has the same bits to let them interrupt on line 14, and bit 31 for all. Bit 0 to 31 written 1 to `DVP_PND` (`0xb00c`) acknowledge.

After an error (F M): bit 4: bits 27:26 of `DVP_CON` (`0xb000`) to 1, and bit 18 of `DVP_XFER` (`0xb018`) off and on; bit 6: bits 6 of `DVP_IE` (`0xb014`) and 18 of `DVP_XFER` off, acknowledge, both on.

## Traps

- Stop the peripheral before the RAM is reused: clear bit 31 of `DVP_IE` (`0xb014`) and bit 0 of `DVP_CON` (`0xb000`).
- 640 x 480 at 12 pictures a second is what the sensors give with [their table](../camera/sensors.md#the-register-table), not a limit of the peripheral, which is unknown.

**Sources.** [The sensors and this peripheral in the original firmware](../../../re/sensor/notes.md).
