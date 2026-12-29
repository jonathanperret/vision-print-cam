# JPEG

Two peripherals, much alike: the first (`0xc000`, line 22) encodes and decodes pictures in RAM; the second (`0xb800`, line 16) encodes what the sensor input (camera interface) sends. The first runs on the camera both ways as described (M). Names such as `JPCON1` in the register table are the maker's (F: they are in a text of the original firmware).

What it handles: baseline JPEG with 8 bits; NV21 on the RAM side; files of 1 or 2 quantizers (quantization tables). Not progressive. Encoding works from 16 x 16 to 2048 x 1536, decoding to at most the source's size (M); the true limits are unknown. The program parses the header itself: the peripheral wants the tables and the coded data, not the file.

## Reset, both ways

1. Mask lines 16 and 22; open clock gate 31 of `CLK_GAT0` (`0x8840`).
2. Bit 2 of `RST_CON0` (`0x8880`) to 0, 1 ms, to 1, 1 ms.
3. `JPEG0_CON1` (`0xc000`) = 0, `JPEG1_CON1` (`0xb800`) = 0; the 40 filter words, eight from `JPEG0_COEF0` (`0xc084`), 32 from `JPEG0_COEF8` (`0xc0c4`); `JPEG0_DEBLOCK` (`0xc148`) = `0x22105105`; `JPEG0_FLG_CLR` (`0xc0b0`) = `ffc`.

The filter words of the scaler (F). To `0xc084`–`0xc0a0`:

```
40000000 3ffa02ff 39f604ff 32f504ff 28f504ff 1df703ff 12fa0200 08fd0100
```

To `0xc0c4`–`0xc140`:

```
00000000 0001fd08 0002fa12 ff03f71d ff04f528 ff04f532 ff04f639 ff02fa3f
00004000 00063dfd fe0f37fc fd192ffb fc2424fc fb2f19fd fc370ffe fd3d0600
40000000 3ffa02ff 39f604ff 32f504ff 28f504ff 1df703ff 12fa0200 08fd0100
00000000 0001fd08 0002fa12 ff03f71d ff04f528 ff04f532 ff04f639 ff02fa3f
```

They read as signed bytes, high byte first, that add up to 64 (I). Word n of the second group's first eight, then word n of the first group, are the 8 weights of position n/8 between two pixels: `ff04f528 28f504ff` is −1 4 −11 40 40 −11 4 −1, half-way. The
next eight words (`00004000` to `fd3d0600`) are 4 weights for each of the same eight positions; the last 16 are the 8 weights again, the words of the first group first. Which set serves brightness or colour, across or down, is not known.

## Decode

Tables, in the on-chip memory at `0x66400`:

| From | Bytes | What |
|---|---|---|
| +0, +64 | 64 each | the two quantizers: the 64 bytes of each as they stand in the file's `DQT` segment, which is zigzag order; not reordered |
| +256 + 32 j | 2 x 16 | table j: first code of each length |
| +384 + 16 j | 16 | table j: number of symbols before each length |
| +448, +460 | 12 | symbols of DC tables 0 and 1 |
| +472, +634 | 162 | symbols of AC tables 0 and 1 |

j is 0, 1 for DC, 2, 3 for AC. The "first code" of a length is worked out as the standard does: start from 0; for each length from 1 to 16, store the code (16 bits, low byte first) and the number of symbols
so far, then code = (code + number of codes of this length) x 2. Clear the 796 bytes first. These addresses are plain memory: store bytes. Then, in this order:

| Register | Value |
|---|---|
| `JPEG0_CON1` (`0xc000`) | `0x60000023`; with bit 16 set when the first component's vertical sampling is 1 (4:2:2). A 4:4:4 file, whose first component has horizontal sampling 1, was never given to the peripheral: see `JPEG0_COM` (`0xc04c`) |
| `JPEG0_CON2` (`0xc004`) | 0 |
| `JPEG0_SIZE0` (`0xc00c`) | width << 16, height, of the file's picture |
| `JPEG0_OBAS` (`0xc010`), `JPEG0_OEND` (`0xc014`) | where the result goes: the plane of brightness (Y), the plane of colour (VU pairs), which may follow it |
| `JPEG0_IBAS` (`0xc020`) | address of the first coded byte (the one after the scan's header), rounded down to 4 |
| `JPEG0_IEND` (`0xc024`), `JPEG0_IPTR` (`0xc028`) | 0: **no length is given** |
| `JPEG0_UBIT` (`0xc02c`) | 8 times what the rounding cut off: the number of bits to skip |
| `JPEG0_DRI` (`0xc034`) | restart interval, 0 for none |
| `JPEG0_INTCON` (`0xc03c`) | `0x80000160` |
| `JPEG0_COM` | which tables each component uses, below |
| `JPEG0_SIZE1` (`0xc078`) | width << 16, height, of the result |
| `JPEG0_XSCALE` (`0xc07c`) | horizontal ratio, below |
| `JPEG0_YSCALE` (`0xc080`) | vertical ratio: ((file's height << 16) + result's height − 1) / result's height |
| `JPEG0_DMAOUTX32` (`0xc0c0`) | file's width << 16, bytes from line to line (the stride) of the result |

**`JPEG0_COM` (`0xc04c`)** has ten bits for each component, the first (Y) from bit 0, the second from bit 10, the third from bit 20:

| Bits of the ten | Meaning | Known |
|---|---|---|
| 2:0 | horizontal sampling: 2 for the first component, 1 for the others | I: these are the values written; others not tried |
| 4:3 | vertical sampling: the first component's own (1 or 2), 1 for the others | M for the first |
| 6 | quantizer: 0 the one stored at +0, 1 the one at +64 | M |
| 8 | DC table: 0 or 1 | M |
| 9 | AC table: 0 or 1 | M |

So the value is `0x902402` (the samplings 2, 1, 1 across, and 1, 1 down for the second and third), plus the first component's vertical sampling << 3, plus the three table bits of each component at 6, 8, 9; 16, 18, 19; 26, 28, 29.
An ordinary file (Y with quantizer 0 and tables 0, both colours with quantizer 1 and tables 1, 4:2:0) gives `349d2412`. A file with more than two different quantizers cannot be given.

**Horizontal ratio**, for a file w wide and a result t wide:

```
e = 0;  r = w
while (r > 1920) { e++;  r = (w + (1 << e) - 1) >> e }
for (c = r / (4 t); c != 0; c >>= 1) e++
r = (w + (1 << e) - 1) >> e
ratio = e << 18 | ((r << 16) + t - 1) / t
```

Set `0x20000063` in `JPEG0_CON1` (`0xc000`): it goes. Wait for bit 6 of `JPEG0_FLG` (`0xc040`); an error is any of `0x3120`. Then set bit 7 of `JPEG0_CON1`; `JPEG0_CON1` = 0; `JPEG0_FLG_CLR` (`0xc0b0`) = `ffc`; `JPEG0_OBAS` (`0xc010`), `JPEG0_OEND` (`0xc014`), `JPEG0_IBAS` (`0xc020`), `JPEG0_IEND` (`0xc024`) = 0.

**The result** is an NV21 picture in rows, not in blocks: at `JPEG0_OBAS` (`0xc010`) the plane of brightness, one byte a pixel, each line starting the number of bytes given in the low half of `JPEG0_DMAOUTX32` (`0xc0c0`) after the one before; at
`JPEG0_OEND` (`0xc014`) the plane of colour, half as many lines, the same distance apart, each a row of pairs V, U for two pixels across and two lines down. For a file of 4:2:2 the peripheral halves the colour's lines itself (M).

(M: files of this camera and of others decode this way, to their own size and smaller.)

**The peripheral has no end of input**: check first that the data ends in `ff d9`, else it reads on; and leave 64 bytes of zeros after it.

## Encode

Tables at `0x66000`: the two quantizers in zigzag order (64 each); numbers of codes, 16 for each of DC 0, DC 1, AC 0, AC 1, from +128; their symbols at +192, +220, +248, +426. Codes looked up by symbol, one entry of 16 bits for each (low byte first), at 2 x symbol: DC at `0x66c00` and `0x66c20`, AC at `0x66800` and `0x66a00`.

**An entry** is `(length − 1) << 12 | (code & fff)`: the length less one in bits 15:12, and **the low 12 bits of the code** in bits 11:0 (F: every one of the 348 entries of the tables this camera was sold with is that; M: files
made with entries built so open everywhere). A code longer than 12 bits does not fit, and its upper bits are not stored anywhere: in the tables of the standard's annex K every such code begins with as many ones as it has
bits over 12 (the one of 15 bits is `7fc0`, stored `efc0`; those of 16 bits are `ff82` to `fffe`, stored as they are), so the peripheral must put ones there (I). **A table with a code longer than 12 bits that does not begin
with ones cannot be given**, as far as is known: keep to annex K, or to tables with no code over 12 bits. Entries of symbols the table does not have are 0.

The quantizers are the peripheral's to use and the program's to choose; the Huffman tables must be those the peripheral will write into the file's header. With the tables of the standard's annex K (the usual ones) the
files open everywhere (M). After the reset above, in this order:

| Register | Value |
|---|---|
| `JPEG0_CON1` (`0xc000`) | `0040ec01`, with field 26:23 = 8 (`0440ec01`); other values of the field not tried |
| `JPEG0_SIZE0` (`0xc00c`), `JPEG0_SIZE1` (`0xc078`) | width << 16, height |
| `JPEG0_XSCALE` (`0xc07c`), `JPEG0_YSCALE` (`0xc080`) | `0x10000` |
| `JPEG0_INTCON` (`0xc03c`) | `0x80000055` |
| `JPEG0_FLG_CLR` (`0xc0b0`) | `ffffffff` |
| `JPEG0_HCNT` (`0xc030`) | `0x03000258` (F: the value the cameras as sold write; what it means is not known) |
| `JPEG0_OBAS` (`0xc010`) | where the file goes |
| `JPEG0_OEND` (`0xc014`) | its end (room in bytes, a multiple of 32, added to the start), with bits 29:28 set |
| `JPEG0_IBAS` (`0xc020`), `JPEG0_IEND` (`0xc024`) | the picture: plane of brightness, plane of colour (NV21, lines a multiple of 32 bytes apart) |

Set bit 8 of `JPEG0_CON1` (`0xc000`), then write 8 to `JPEG0_ELINECNT` (`0xc0a4`), then **`0x320`** (800 in decimal) to `JPEG0_ELINECNT` (F M). Read `JPEG0_FLG` (`0xc040`) again and again until bit 6 is set: done. It has failed if at any reading one of bits 13, 12, 8 or 5 is set (mask `0x3120`), or if one of bits 7, 3 or 0 (mask `0x89`) is set while bit 6 is still clear; give the wait an end as well. `JPEG0_OLTA` (`0xc01c`) is the end of the file, rounded up to 8 bytes:
look back up to 7 bytes for `ff d9`. The peripheral writes the header too. Then stop it as after a decode.

### Enlarging while encoding

The scaler comes before the encoder: a small picture in RAM gives a larger file, and the enlarged picture is never in RAM. As above, but for (F; O: 220 x 176 to seven sizes from 320 x 240 to 2048 x 1536; not tried on this camera):

| Register | Value |
|---|---|
| `JPEG0_SIZE0` (`0xc00c`) | the file's picture: width << 16, height |
| `JPEG0_SIZE1` (`0xc078`) | the picture in RAM: width << 16, height |
| `JPEG0_XSCALE` (`0xc07c`) | ((width in RAM << 16) + file's width − 1) / file's width |
| `JPEG0_YSCALE` (`0xc080`) | the same with the heights |

The lines in RAM are the width there, rounded up to 32 bytes, apart (O). **It does not reduce**: code that drives it never asks for a file smaller than the picture (F), and the one try gave spoilt blocks (O). The decoder is not known to enlarge: the
cameras as sold encode a picture larger, then decode that file, to enlarge a picture in RAM (F).

**Files larger than one job gives** (F; how it looks is not known). The cameras as sold cut the picture in RAM into tiles, 2 across, or 4 when the file is to be more than 8000 pixels wide, so that no tile is wider than 4000; enlarge and encode each with
the second peripheral; and make one file of them, which needs no decoding:

1. the header is the first tile's, with the height and width in its `SOF0` multiplied by the number of tiles down and across;
2. the coded data has a restart marker between intervals (I: one interval for each row of 16 lines of a tile). For each such row, the interval of each tile of the row of tiles is taken in turn, from left to right;
3. the markers are numbered again, `ff d0` to `ff d7` and round, through the whole file; a tile's own `ff d9` becomes such a marker, but for the last.

A restart resets the DC predictions, which is why the intervals can be put side by side. The tiles do not overlap: the scaler cannot see across their edges, which may show (I).

### Example

The reset, and a picture of 320 x 240 at `0x02100000` encoded to a file at `0x02200000`. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros; and the encoder's tables stored at `0x66000` and after, as above, which is the longer part and is not shown.

```
    .equ    LUMA,   0x02100000              # 320 x 240, then the colour
    .equ    CHROMA, LUMA + 320 * 240
    .equ    FILE,   0x02200000
    .equ    ROOM,   0x10000                 # bytes, a multiple of 32
    clrb    PIC_IE, PIC_IE_JPEG1 | PIC_IE_JPEG0 # "Reset", 1: lines 16 and 22 masked, clock gate 31
    clrb    CLK_GAT0, CLK_GAT0_JPEG0
    clrb    RST_CON0, RST_CON0_JPEG0        # 2
    wait    1
    setb    RST_CON0, RST_CON0_JPEG0
    wait    1
    wr      JPEG0_CON1, 0                   # 3
    wr      JPEG1_CON1, 0
    la      r7, jpeg_filter                 #    the filter words: eight from JPEG0_COEF0,
    li      r5, JPEG0_COEF0
    l.addi  r6, r0, 8
    l.jal   jpeg_words
    li      r5, JPEG0_COEF8                 #    32 from JPEG0_COEF8
    l.addi  r6, r0, 32
    l.jal   jpeg_words
    wr      JPEG0_DEBLOCK, 0x22105105
    wr      JPEG0_FLG_CLR, 0xffc
#   here: the tables at 0x66000, and the picture's two planes written back from the data cache
    wr      JPEG0_CON1, 0x0440ec01          # "Encode"
    wr      JPEG0_SIZE0, 320 << 16 | 240
    wr      JPEG0_SIZE1, 320 << 16 | 240
    wr      JPEG0_XSCALE, 0x10000
    wr      JPEG0_YSCALE, 0x10000
    wr      JPEG0_INTCON, JPEG0_INTCON_ENC
    wr      JPEG0_FLG_CLR, 0xffffffff
    wr      JPEG0_HCNT, JPEG0_HCNT_ENC
    wr      JPEG0_OBAS, FILE
    wr      JPEG0_OEND, (FILE + ROOM) | 0x30000000
    wr      JPEG0_IBAS, LUMA
    wr      JPEG0_IEND, CHROMA
    setb    JPEG0_CON1, JPEG0_CON1_ENCSTART # bit 8,
    wr      JPEG0_ELINECNT, 8               # then 8,
    wr      JPEG0_ELINECNT, 0x320           # then 0x320: it goes
3:  l.mfspr r5, r0, JPEG0_FLG               # read again and again; give this wait an end
    l.andi  r3, r5, JPEG0_FLG_DECERR
    l.sfnei r3, 0
    l.bf    jpeg_failed
    l.andi  r3, r5, JPEG0_FLG_DONE
    l.sfnei r3, 0
    l.bf    4f                              # bit 6: done
    l.andi  r3, r5, JPEG0_FLG_ENCERR
    l.sfnei r3, 0
    l.bf    jpeg_failed
    l.j     3b
4:  l.mfspr r6, r0, JPEG0_OLTA              # the file's end, rounded up to 8 bytes: look back for ff d9
jpeg_failed:
    setb    JPEG0_CON1, JPEG0_CON1_STOP     # stop it, as after a decode
    wr      JPEG0_CON1, 0
    wr      JPEG0_FLG_CLR, 0xffc
    wr      JPEG0_OBAS, 0
    wr      JPEG0_OEND, 0
    wr      JPEG0_IBAS, 0
    wr      JPEG0_IEND, 0
#   here: the file's cache lines invalidated before the CPU reads it
    l.j     jpeg_end
jpeg_words:                                 # r6 words from r7 on, to the registers from r5 on
    l.lwz   r3, 0(r7)
    l.mtspr r5, r3, 0
    l.addi  r7, r7, 4
    l.addi  r5, r5, 4
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    jpeg_words
    l.jr    r9
jpeg_filter:
    .word   0x40000000, 0x3ffa02ff, 0x39f604ff, 0x32f504ff, 0x28f504ff, 0x1df703ff, 0x12fa0200, 0x08fd0100
    .word   0x00000000, 0x0001fd08, 0x0002fa12, 0xff03f71d, 0xff04f528, 0xff04f532, 0xff04f639, 0xff02fa3f
    .word   0x00004000, 0x00063dfd, 0xfe0f37fc, 0xfd192ffb, 0xfc2424fc, 0xfb2f19fd, 0xfc370ffe, 0xfd3d0600
    .word   0x40000000, 0x3ffa02ff, 0x39f604ff, 0x32f504ff, 0x28f504ff, 0x1df703ff, 0x12fa0200, 0x08fd0100
    .word   0x00000000, 0x0001fd08, 0x0002fa12, 0xff03f71d, 0xff04f528, 0xff04f532, 0xff04f639, 0xff02fa3f
jpeg_end:
```

Run in an emulator of this camera only, with the tables of the standard's annex K stored beforehand and a model of the encoder that writes a header of its author's: the file from `0x02200000` to the address in r6 opened in an ordinary JPEG
reader as the picture given, 320 x 240. **Not run on a camera.**

Three overlays can be put on the picture while it is encoded, `0xc050`–`0xc074`, to stamp a date for one (F, I; not tried, their registers not worked out).

## Second JPEG peripheral

`0xb800`–`0xb954`, same clock gate 31 and clock gate 26, line 16. Its registers follow the first one's at the same distances for most: size `JPEG1_SIZE0` (`0xb80c`), output `JPEG1_OBAS` (`0xb810`) and `JPEG1_OEND` (`0xb814`), flags `JPEG1_FLG` (`0xb840`), cleared by `JPEG1_FLG_CLR` (`0xb8b0`), overlays `0xb850`…, scaler `0xb87c`… , [enlarging](#enlarging-while-encoding) in the same way. Its tables are at `0x64000` and `0x64800`, laid out as the first one's encoder tables at `0x66000` and `0x66800` (F).

It takes its picture from the sensor input or, with bit 10 of `JPEG1_CON1` (`0xb800`) set, from RAM: `JPEG1_IBAS` (`0xb820`), `JPEG1_IEND` (`0xb824`) (F). From the sensor input, it is started once and then makes one file for
each picture of the sensor (bits 19 and 20 of `DVP_XFER` (`0xb018`)); field 26:23 of `JPEG1_CON1` (`0xb800`) chooses among the quantizer sets, to be moved up and down to keep the size of films steady (F). **Not tried**: this page does not hold enough to drive it.

## Traps

- The table memory has no names in hardware: both ways write other layouts to the same place, so write the tables before every job.
- Input written by the CPU has to be cleaned from the cache, output invalidated in it.
- Files from other cameras are often progressive or have sampling this peripheral does not take: those need a decoder in software.

**Sources.** [The JPEG peripheral on another camera](../../../re/soc/jpeg.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
