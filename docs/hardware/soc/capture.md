# Sensor input

The block at `0xb000`–`0xb1e8` takes the 8-bit bus of an image sensor and writes pictures to the RAM by itself, scaled if wanted. Works on the camera: [capture.rs](../../../rust-sdk/apx/src/capture.rs) (M), written after the stock firmware, `0x0202ef94`–`0x0202feb0` (F). The two sensors, how they
are powered, chosen and set: [../camera/sensors.md](../camera/sensors.md).

## Paths

```
sensor --> window --+--> raw picture (0xb040.., 0xb050..)          not used by our programs
                    +--> scaler --+--> RAM, NV21 (0xb060, 0xb064)
                                  +--> second JPEG block (bits 19, 20 of 0xb018)
```

- **Scaled picture**: NV21, any even size up to the sensor's as far as we tried (640 x 480 and 320 x 240, M). This is what a live view and a photo use.
- **Raw picture**: the sensor's bytes as they come, two sets of registers for two buffers (F).
- **To the JPEG block**: the stock firmware's way to make films; the pictures do not pass through the CPU ([jpeg.md](jpeg.md#second-block)) (F).

## Start

Before it: the sensor powered and set, its clock running (selector 15), the bits of its pins set in `0x8100`, as inputs ([gpio.md](gpio.md#what-is-routed-where)).

| Step | Write |
|---|---|
| 1 | open gate 27 of `0x8840`; `0xb000` = 0 |
| 2 | `0xb000` = `286` for this camera's sensors: type 3 (field 7:6 = 2), byte order 2 (9:8), polarities 1 and 1 (bits 2, 1) |
| 3 | `0xb01c` = `01df027f`: 480 lines and 640 columns, less one; `0xb014` = `8002f818` |
| 4 | scaler: `0xb030` = 640 << 16, `0xb034` = 480 << 16 (the part to scale: end, start); bit 17 of `0xb004`; `0xb180` = h << 16, w; `0xb184` = (640 << 16) / (w / 2), `0xb188` = (480 << 16) / (h / 2); 24 filter words from `0xb18c` |
| 5 | `0xb068` = bytes from line to line; bit 22 of `0xb004` |
| 6 | bit 19 of `0xb008`: take the settings. Clear bit 17 and set bit 21 of `0xb018` |
| 7 | `0xb060`, `0xb064` = where to; wait until bit 19 of `0xb008` is 0 (at most 60 ms) |
| 8 | `0xb00c` = `5a`; set `8008005a` in `0xb014`; set bit 18 of `0xb018` |
| 9 | bit 31 of `0xb014` and bit 0 of `0xb000`: it runs |

For each picture: wait for bit 1 of `0xb00c`; write what was read back to `0xb00c`; drop the picture's cache lines; set `0xb060` and `0xb064` for the next one, then bit 18 of `0xb018`. If the bit is not set in time, that frame is lost and the next is taken.

The CPU's cache does not see the block's writes. Buffers are on multiples of 32, so are the lines' lengths.

## Events: `0xb00c`

| Bit | Event | Known |
|---|---|---|
| 0 | raw picture done | F |
| 1 | scaled picture done | M |
| 3 | start of a frame | F I |
| 4 | an error of the input | F I |
| 6 | an error of the scaled output | F I |
| 5, 8, 11, 17, 18, 19 (`e0970` with the two above) | errors | F, ? each |
| 15:14 | looked at by the stock firmware | ? |

`0xb014` has the same bits to let them interrupt on line 14, and bit 31 for all. Bit 0 to 31 written 1 to `0xb00c` acknowledge.

After an error the stock handler, and ours, does this: bit 4: bits 27:26 of `0xb000` to 1, and bit 18 of `0xb018` off and on; bit 6: bits 6 of `0xb014` and 18 of `0xb018` off, acknowledge, both on.

## Traps

- **The stock firmware stops for good after more than 100 errors with no good event between them** (`0x0202f0f0`–`0x0202f0fc`): a program that starts it with a wrong clock or pin sees a frozen camera.
- Stop the block before the RAM is reused: clear bit 31 of `0xb014` and bit 0 of `0xb000`.
- 640 x 480 at 12 pictures a second is what the sensors give with the stock table, not a limit of the block, which is unknown.
