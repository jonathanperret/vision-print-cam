# JPEG

Two blocks, much alike: the first (`0xc000`, line 22) encodes and decodes pictures in RAM; the second (`0xb800`, line 16) encodes what the sensor input sends. Ours: [jpeg/hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs), run on the camera both ways (M). Stock: decoder `0x02031c80`–`0x02032570`, encoder
`0x02032574`–`0x02032b24` (F). Names such as `JPCON1` are the maker's: the stock firmware prints the registers with them. The study of another camera: [soc/jpeg.md](../../../re/soc/jpeg.md) (O).

What it handles: baseline JPEG with 8 bits; NV21 on the RAM side; files of 1 or 2 quantizers. Not progressive. We encode from 16 x 16 to 2048 x 1536, and decode to at most the source's size; the true limits are unknown. The program parses the header itself: the block wants the tables and the coded data, not the file.

## Reset, both ways

1. Mask lines 16 and 22; open gate 31 of `0x8840`.
2. Bit 2 of `0x8880` to 0, 1 ms, to 1, 1 ms.
3. `0xc000` = 0, `0xb800` = 0; the 40 filter words, eight from `0xc084`, 32 from `0xc0c4`; `0xc148` = `22105105`; `0xc0b0` = `ffc`.

## Decode

Tables, in the on-chip memory at `0x66400`:

| From | Bytes | What |
|---|---|---|
| +0, +64 | 64 each | the two quantizers, in the file's order |
| +256 + 32 j | 2 x 16 | table j: first code of each length |
| +384 + 16 j | 16 | table j: number of symbols before each length |
| +448, +460 | 12 | symbols of DC tables 0 and 1 |
| +472, +634 | 162 | symbols of AC tables 0 and 1 |

j is 0, 1 for DC, 2, 3 for AC. Then:

| Register | Value |
|---|---|
| `0xc000` | `60000023`, bit 16 for the vertical sampling |
| `0xc00c` | width << 16, height, of the file's picture |
| `0xc010`, `0xc014` | brightness, colour, of the result |
| `0xc020` | first coded byte, rounded down to 4; `0xc02c` = 8 times what was cut off |
| `0xc024`, `0xc028` | 0: **no length is given** |
| `0xc034` | restart interval |
| `0xc04c` | `902402` and which tables each component uses |
| `0xc078`, `0xc07c`, `0xc080` | size of the result, ratios |
| `0xc0c0` | width << 16, bytes from line to line of the result |
| `0xc03c` | `80000160` |

Set `20000063` in `0xc000`: it goes. Wait for bit 6 of `0xc040`; an error is any of `3120`.

**The block has no end of input**: check first that the data ends in `ff d9`, else it reads on.

## Encode

Tables at `0x66000`: the two quantizers in zigzag order (64 each); numbers of codes, 16 for each of DC 0, DC 1, AC 0, AC 1, from +128; their symbols at +192, +220, +248, +426. Codes looked up by symbol, 16 bits each, (length − 1) << 12 | code: DC at `0x66c00` and `0x66c20`, AC at `0x66800` and `0x66a00`.

| Register | Value |
|---|---|
| `0xc000` | `0040ec01`, field 26:23 = number of the quantizer set, 8 in ours |
| `0xc00c`, `0xc078` | size; `0xc07c` = `0xc080` = `10000` |
| `0xc03c` | `80000055`; `0xc0b0` = `ffffffff`; `0xc030` = `03000258` |
| `0xc010`, `0xc014` | start of the file; its end, with bits 29:28 set |
| `0xc020`, `0xc024` | brightness, colour |

Set bit 8 of `0xc000`, then `0xc0a4` = 8 and `0xc0a4` = 800. Wait for bit 6 of `0xc040`; an error is any of `89`. `0xc01c` is the end of the file, rounded up to 8 bytes: look back for `ff d9`. The block writes the header too.

Three overlays can be put on the picture while it is encoded, `0xc050`–`0xc074`: the stock firmware's way to stamp a date (F, I).

## Second block

`0xb800`–`0xb954`, same gate 31 and gate 26, line 16. Its registers follow the first one's at the same distances for most: size `0xb80c`, output `0xb810` and `0xb814`, flags `0xb840`, cleared by `0xb8b0`, overlays `0xb850`…, scaler `0xb87c`… . It is started once and then makes one file for
each picture of the sensor (bits 19 and 20 of `0xb018`); field 26:23 of `0xb800` chooses among the quantizer sets, which the stock firmware moves up and down to keep the size of films steady (F). We have never driven it.

## Traps

- The table memory has no names in hardware: both ways write other layouts to the same place, so write the tables before every job.
- Input written by the CPU has to be cleaned from the cache, output dropped from it.
- Files from other cameras are often progressive or have sampling this block does not take; ours falls back to a decoder in software.
