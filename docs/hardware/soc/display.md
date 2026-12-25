# Screen: compositor and screen controller

Two blocks in a row. The **compositor** (`0xc800`…) reads pictures from the RAM, scales the main one, lays overlays on it, and makes RGB pixels. The **screen controller** (`0xa800`…) cuts them into bytes and sends them to the panel. The panel keeps its own picture: nothing has to be sent again. The panel of
this camera, its commands and orientations: [../camera/screen.md](../camera/screen.md).

Our [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) works on the camera for one picture without overlays (M). The rest is read in the stock firmware, which draws its menus with overlays (F): `0x02030300`–`0x02030aff` for the controller, `0x0202e228`–`0x0202ef40` for the compositor.

There are no tiles, sprites, palettes for the main picture nor scroll registers: moving things are drawn by the program in the picture. A scroll can be had by moving the address of the picture.

## From picture to panel

**Main picture**: NV21, that is one byte of brightness a pixel, then for each 2 x 2 pixels one byte V and one byte U, in a plane of its own. Widths and heights are even; both planes and the bytes from line to line are multiples of 32. No other format was tried (?).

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

Ratios in `0xc920` (across) and `0xc924` (down): (source << 16) / target. `0xc928` and `0xc92c` hold both sizes. 40 words of filter from `0xc880`; the stock table for 1 to 1 is at `0x0206ad54`. Other ratios: the stock firmware uses them for its zoomed views (`0x0202ec94`…, F); our programs do not. The limits are unknown.

## `0xc818`, parts on

| Bit | Part | Known |
|---|---|---|
| 0 | main picture | F M |
| 1, 2 | overlays 0, 1 | F |
| 4 | main picture at the place in `0xc860` on a background | F |
| 7 | scaler | F M |
| 10:8 | order in which the pixels are read, 0 to 6: turns and mirrors | F, ? which |
| 12 | cleared at the set-up | ? |
| 13 | colour adjustment by the four fields of `0xc838` | F I |
| 14 | gamma tables | F |
| 18:15 | output format: `a` for RGB565 | F M |
| 19 | something with `0xc864`, `0xc868` | ? |
| 20 | matrix `0xc86c`–`0xc878`, three rows of three numbers of 10 bits, then three of 5 bits | F I |
| 21, 31:22 | cleared or set together at the set-up | ? |

**Overlays** (F, not tried by us): each has a size, a place, an address and a length (`0xc83c`–`0xc858`), and options in `0xc85c`; the stock firmware keeps its menus and status bars in them, in a compressed form that the block at `0xd000` may write ([copy.md](copy.md)). The
format is an [open question](../open-questions.md).

**Gamma**: three tables of 512 bytes at `0x50800`, `0x50a00`, `0x50c00` (red, green, blue by their order, I).

**Background**: colour in `0xc814`, 8 bits each.

## The controller's events

`0xa804`: bits 0 to 4 say what happened, writing bit 8 + n acknowledges n, bit 16 + n lets it interrupt (line 4).

| n | Event | Known |
|---|---|---|
| 0, 1, 2 | the stock firmware has hooks for them and sets none that we found | ? |
| 3 | the frame is sent | M |
| 4 | the panel's tearing line went up | M |
| 7 (acknowledged by 15) | an error, by its treatment | I |
| 31 | ready for the next byte (state, not an event) | M |

`0xa800`: 0 on; 1 send the frame; 4 on while in use; 5 look at the tearing line; 6 another option of it.

## Tearing, or when to send

The panel refreshes itself from its memory, and tells when it starts over by its tearing line. A frame sent from that moment on, **in the panel's own order**, stays behind the refresh and shows no break. There is no register with the line being refreshed: the event is all there is.

1. `0xa800` = `31`, `0xc800` = 3; clear event 4 (`0xa804` = `00901000`).
2. Wait for bit 4 of `0xa804`, at most 40 ms.
3. `0xa800` = `33`.

Or let the interrupt do step 3, as the stock firmware does. On this camera an event comes every 19.04 ms (M), and a full frame takes about 12.

## Single bytes

`0xa858` = byte, then wait for bit 31 of `0xa804`. Whether it is a command or data is a pin of the program's (PE2 here): the stock firmware waits about 200 loops after changing it. For set-up commands and small things; too slow for pictures.

## Set-up

Gates 25 and 7 open; `0x8348` 9:6 = 13; the pins ([../camera/board.md](../camera/board.md)); `0xa808` = 6 pulse length, `0xa80c` = `44` polarities, `0xa810` = `090000ff`, `0x887c` = `28` divider; the unused ones 0; `0xc804` = `f`, `0xc81c` = `707`, `0xc838` = `4000`; filter words; `0xa800` = `11`.
These numbers come with this panel and this bus.
