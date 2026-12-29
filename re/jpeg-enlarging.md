# Enlarging while encoding, and the stock firmware's large photos

Read in the stock firmware's disassembly on 2026-12-29; nothing run on the camera. What it says of the hardware is in [docs/hardware/soc/jpeg.md](../docs/hardware/soc/jpeg.md#enlarging-while-encoding).

| Address | What |
|---|---|
| `0x02032574` | set-up of the first peripheral's encoder: (table set, quantizer number, source width, source height, file's width, file's height). The source is cut to the file's size when larger; `0xc078` = source, `0xc00c` = file, `0xc07c` and `0xc080` = source / file in 16.16, rounded up |
| `0x0203f0c4`, `0x02049b14` | its two callers: both decode a file, encode it larger, and decode that. Not the way photos are made |
| `0x02031688` | the same four registers for the second peripheral, `0xb878`, `0xb80c`, `0xb87c`, `0xb880` |
| `0x0203190c` | set-up of the second peripheral; its first argument, not 0, sets bit 10 of `0xb800`: the callers that then give planes in RAM (`0x020318f0`: `0xb820`, `0xb824`) pass 1, the one that starts the sensor input passes 0 |
| `0x0202c700` | the second peripheral's tables, to `0x64000`–`0x643ff` and `0x64800`–`0x64c3f` |
| up to `0x020525b4` | a photo in tiles. The number of tiles, 6 to 80, is chosen by the setting 26 (values `0x8100008c` to `0x8100009b`) and by the shape, 640 x 480 or 640 x 360 in RAM. 2 columns, or 4 when the file is wider than 8000 (`0x020520a0`) |
| `0x02051094`, `0x02051398` | cut the picture into tiles, one after the other in RAM, for 2 and for 4 columns |
| `0x020508f8` | joins a row of tiles: header of the first with its `SOF0` sizes multiplied, then the restart intervals of the tiles in turn, their markers numbered again |
| `0x02069998` | sizes, height then width, 16 bits each: 5120 x 9280, 4480 x 8064, 3744 x 6656, 3456 x 6144, 3168 x 5632, 3168 x 5440, 2688 x 4768, 2496 x 4224, 2112 x 3840, 1728 x 3072, 1344 x 2400, 1152 x 2048, 768 x 1376. Its use was not traced: that these are the photo menu's 16:9 sizes is a guess |

**The filter word.** Our driver and the reference had `ff023ffa` for the eighth word of the 8-tap filter's second half, where the stock firmware writes `ff02fa3f` in its three copies. With it the eight weights of position 7/8 are −1 2 −6 63 8 −3 1 0, the mirror
of those of 1/8, as at the other positions; before, −6 and 63 were exchanged. An encoding at the picture's own size should not use that position; a decode to a smaller size can.
