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
| 1 | open clock gate 27 of `0x8840`; `0xb000` = 0 |
| 2 | `0xb000` = `0x286` (hexadecimal, as every value in code font) for this camera's sensors: type 3 (field 7:6 = 2), byte order 2 (9:8), polarities 1 and 1 (bits 2, 1) |
| 3 | `0xb01c` = `01df027f`: 480 lines and 640 columns, less one; `0xb014` = `8002f818` |
| 4 | scaler: `0xb030` = 640 << 16, `0xb034` = 480 << 16 (the part to scale: end, start); bit 17 of `0xb004`; `0xb180` = h << 16, w, where **w and h are the width and height of the scaled picture** wanted in RAM (320 and 240 for a live view); `0xb184` = (640 << 16) / (w / 2), `0xb188` = (480 << 16) / (h / 2); 24 filter words from `0xb18c` |
| 5 | `0xb068` = bytes from line to line (the stride); bit 22 of `0xb004` |
| 6 | bit 19 of `0xb008`: take the settings. Clear bit 17 and set bit 21 of `0xb018` |
| 7 | `0xb060`, `0xb064` = where to; wait until bit 19 of `0xb008` is 0 (at most 60 ms) |
| 8 | `0xb00c` = `5a` (acknowledges old events); OR `8008005a` into `0xb014`, keeping its other bits; set bit 18 of `0xb018` |
| 9 | bit 31 of `0xb014` and bit 0 of `0xb000`: it runs |

The 24 filter words of step 4, to `0xb18c`, `0xb190`, … `0xb1e8` (F: the values the cameras as sold write; M: the pictures are right with them, at both sizes; how they are made was not worked out):

```
2113fefe 01fefe13 2010fdff 01fdff17 220cfcff 01fc001a 1f09fc00 00fc031d
2006fc00 00fc061c 1d03fc00 00fc091f 1a00fc01 fffc0c22 17fffd01 fffd1020
fe112011 ff141f0e 00171f0a 02191e07 051b1b05 071e1902 0a1f1700 0e1f14ff
```

For each picture: wait for bit 1 of `0xb00c`; write what was read back to `0xb00c`; invalidate the picture's cache lines; set `0xb060` and `0xb064` for the next one, then bit 18 of `0xb018`. If the bit is not set in time, that frame is lost and the next is taken.

The CPU's cache does not see the peripheral's writes. Buffers are on multiples of 32, so are the lines' lengths.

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

`0xb014` has the same bits to let them interrupt on line 14, and bit 31 for all. Bit 0 to 31 written 1 to `0xb00c` acknowledge.

After an error (F M): bit 4: bits 27:26 of `0xb000` to 1, and bit 18 of `0xb018` off and on; bit 6: bits 6 of `0xb014` and 18 of `0xb018` off, acknowledge, both on.

## Traps

- Stop the peripheral before the RAM is reused: clear bit 31 of `0xb014` and bit 0 of `0xb000`.
- 640 x 480 at 12 pictures a second is what the sensors give with [their table](../camera/sensors.md#the-register-table), not a limit of the peripheral, which is unknown.

**Sources.** [The sensors and this peripheral in the original firmware](../../../re/sensor/notes.md).
