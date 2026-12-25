# Screen: compositor and screen controller

Two blocks in a row. The **compositor** (`0xc800`…) reads pictures from the RAM, scales the main one, lays overlays on it, and makes RGB pixels. The **screen controller** (`0xa800`…) cuts them into bytes and sends them to the panel. The panel keeps its own picture: nothing has to be sent again. The panel of
this camera, its commands and orientations: [../camera/screen.md](../camera/screen.md).

Our [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) works on the camera for one picture without overlays (M). The rest is read in the stock firmware, which draws its menus with overlays (F), and tried with
[rust-sdk/compositor](../../../rust-sdk/compositor/README.md) ([story](../../../re/compositor.md)), where M stands for what the program measured; what the screen showed has not been looked at yet: `0x02030300`–`0x02030aff` for the controller, `0x0202e228`–`0x0202ef40` for the compositor.

There are no tiles, sprites nor scroll registers, and no palette for the main picture (the overlays have one): moving things are drawn by the program in the picture. A scroll can be had by moving the address of the picture.

## From picture to panel

**Main picture**: NV21, that is one byte of brightness a pixel, then for each 2 x 2 pixels one byte V and one byte U, in a plane of its own. Widths and heights are even; both planes and the bytes from line to line are multiples of 32. The stock driver has no field for another format (F); bits 5, 6, 11, 12, 19 and 21 of `0xc818` change nothing in the time (M), what they show is to be looked at (?).

Sending a frame, engines idle (M):

| Step | Write |
|---|---|
| 1 | write the planes back from the data cache |
| 2 | to the panel, byte by byte: where the picture goes, then "write memory"; then the data line (PE2) high |
| 3 | `0xa800` = 0, `0xc800` = 0; `0xa804` = `00809f00` (clears events); `0xc80c` = 0 |
| 4 | `0xc810` = `0xc820` = (h − 1) << 16, w − 1; planes in `0xc828`, `0xc830`; line lengths / 4 in `0xc82c`, `0xc834` |
| 5 | scaler: `0xc920` = `0xc924` = `10000`; `0xc928` = source size, `0xc92c` = size on the panel |
| 6 | `0xc818` = `52081` |
| 7 | `0xa840` w, `0xa844` h, `0xa848` w − 1, `0xa84c` h − 1, `0xa854` = 2 w h − 1; `0xa85c` = `02100008`; `0xa868` = `0xa86c` = 0 |
| 8 | `0xa800` = `11`, `0xc800` = 3, `0xa800` = `13`: it goes |
| 9 | done when bits 31 and 3 of `0xa804` and bit 0 of `0xc80c` are 1. Then `0xc800`, `0xc818`, planes, `0xc80c` = 0, `0xa804` = `00800800` |

A full frame takes about 12 ms at this camera's bus speed (M: 165 in 2 s one after the other, [interrupts.md](../../../re/interrupts.md)). The CPU is free meanwhile. **Bit 7 of `0xc818`, the scaler, is needed even at 1 to 1**: without it the rows come out scrambled (O, and kept).

## The scaler

Ratios in `0xc920` (across) and `0xc924` (down): (source << 16) / target. `0xc928` = source size, `0xc92c` = target size (F, `0x0202ed60`). 40 words of filter from `0xc880`; the one stock table is at `0x0206ad54`.

- **For any ratio but 1, `0xc820` is the target size** (M). The stock routine writes the source size there, but both its callers (`0x02033a1c`, `0x02034c08`) ask for 1 to 1, so it never matters to it (F).
- With the source size there, enlarging stops: bit 7 of `0xa804` comes, bit 0 of `0xc80c` never does (M).
- Transfers that ended, with the target size in `0xc820` (M): enlarged 2 times (160 x 120 to the whole screen), 3 times, 1.5, 1.1, 1.03, one direction alone; made smaller to 300 x 200, 240 x 180 and 160 x 120. From 320 x 240 to 80 x 60 and
  less, and to 52 x 40 from 160 x 120, it stops with the same error: the limit is between 1/2 and 1/3.
- **It costs no time**: 160 x 120 to 320 x 240 takes the 11.8 ms of any whole picture (M).
- The filter: five groups of 8 words. Four let the nearest pixel through; the third looks like four weights (sum 64) for each of 8 positions between two pixels (I). Which group is for which direction: ?

That a transfer ends does not say that the picture is right: that has to be looked at (?).

## `0xc818`, parts on

| Bit | Part | Known |
|---|---|---|
| 0 | main picture | F M |
| 1, 2 | overlays 0, 1 | F |
| 4 | main picture at the place in `0xc860` on a background | F |
| 7 | scaler | F M |
| 10:8 | order in which the pixels are read: turns and mirrors, below | F, I |
| 12 | cleared at the set-up | ? |
| 13 | colour adjustment by the four fields of `0xc838` | F I |
| 14 | gamma tables | F |
| 18:15 | output format: `a` for RGB565 | F M |
| 19 | something with `0xc864`, `0xc868` | ? |
| 20 | matrix `0xc86c`–`0xc878`, three rows of three numbers of 10 bits, then three of 5 bits | F I |
| 21, 31:22 | on, and a number, the sum of two of the panel's settings less one (`0x02034340`): a line? | ? |

**The order.** The addresses in `0xc828` and `0xc830` are those of the pixel read first, not of the picture; it may be the last byte of a line. The stock firmware's rule (`0x0203dd14`, F), for a picture of w x h, `pitch` bytes a line:

| Order | First pixel | So, probably (I) |
|---|---|---|
| 0 | the first | as it is |
| 1 | (h − 1) `pitch` | upside down, mirrored |
| 2 | w − 1 | mirrored left to right |
| 3 | both | turned by a half |
| 4 | w − 1 | turned by a quarter to the left |
| 5 | (h − 1) `pitch` | turned by a quarter to the right |
| 6 | the first (no rule in the firmware) | lines and columns swapped |

In the colour plane the same with h / 2 lines. What each shows, and which size goes with 4 to 6, is still to be looked at (?). **No order makes the transfer longer**, and none stops it: 386 to 388 ticks for a whole picture, landscape or in the
panel's order (M). The stock firmware does not use 4 and 5: it turns the picture with the [rotation engine](copy.md#rotation-engine), then sends it in the order 0 or 3 (`0x0203df68`, F).

**Overlays**: two (F). One byte a pixel, with a palette each.

| What | How | Known |
|---|---|---|
| Size, place, address, length | `0xc83c`–`0xc848`, `0xc84c`–`0xc858`. Place: signed. Length: up to a multiple of 8, less one | F |
| Lines | follow each other with no gap: there is no register for a line's length | F |
| Palette | 256 words at `0x50000` for overlay 0, by the firmware's copy. For overlay 1 it has the odd `0x507de` and never uses it; `0x50400` is a guess | F, ? |
| A palette word | RGB565 in the low half; byte 2 is 0 or `1f` in the firmware's palettes: how opaque, 0 to 31? | F, I |
| Packed data | runs, as the [block at `0xd000`](copy.md#block-at-0xd000) writes them. A byte `ff` in the last place of a word marks a run, so colour 255 is not to be used there | F M, I that the compositor unpacks it |
| Options `0xc85c` | per overlay 16 bits, `2f` of them used; always 0 in the firmware | F, ? |
| Alone, without the main picture | bit 0 of `0xc818` off: the transfer ends as usual | M |
| Time | none: a whole picture takes 11.8 ms with, without, or only an overlay | M |

**Gamma**: three tables of 512 bytes at `0x50800`, `0x50a00`, `0x50c00` (red, green, blue by their order, I).

**Background**: colour in `0xc814`, 8 bits each.

## The controller's events

`0xa804`: bits 0 to 4 say what happened, writing bit 8 + n acknowledges n, bit 16 + n lets it interrupt (line 4).

| n | Event | Known |
|---|---|---|
| 0, 1, 2 | the stock firmware has hooks for them and sets none that we found | ? |
| 3 | the frame is sent | M |
| 4 | the panel's tearing line went up | M |
| 7 (acknowledged by 15) | an error: the compositor stopped before it had given all the pixels | M (enlarging with a wrong size) |
| 31 | ready for the next byte (state, not an event) | M |

`0xa800`: 0 on; 1 send the frame; 4 on while in use; 5 look at the tearing line; 6 another option of it.

## Tearing, or when to send

The panel refreshes itself from its memory, and tells when it starts over by its tearing line. A frame sent from that moment on, **in the panel's own order**, stays behind the refresh and shows no break. The [rotation engine](copy.md#rotation-engine) turns a landscape picture into that order in 1.3 ms, without the CPU. There is no register with the line being refreshed: the event is all there is.

1. `0xa800` = `31`, `0xc800` = 3; clear event 4 (`0xa804` = `00901000`).
2. Wait for bit 4 of `0xa804`, at most 40 ms.
3. `0xa800` = `33`.

Or let the interrupt do step 3, as the stock firmware does. On this camera an event comes every 19.04 ms (M), and a full frame takes about 12.

## Single bytes

`0xa858` = byte, then wait for bit 31 of `0xa804`. Whether it is a command or data is a pin of the program's (PE2 here): the stock firmware waits about 200 loops after changing it. For set-up commands and small things; too slow for pictures.

## Set-up

Gates 25 and 7 open; `0x8348` 9:6 = 13; the pins ([../camera/board.md](../camera/board.md)); `0xa808` = 6 pulse length, `0xa80c` = `44` polarities, `0xa810` = `090000ff`, `0x887c` = `28` divider; the unused ones 0; `0xc804` = `f`, `0xc81c` = `707`, `0xc838` = `4000`; filter words; `0xa800` = `11`.
These numbers come with this panel and this bus.
