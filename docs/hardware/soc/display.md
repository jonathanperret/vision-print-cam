# Screen: compositor and screen controller

Two blocks in a row. The **compositor** (`0xc800`…) reads pictures from the RAM, scales the main one, lays overlays on it, and makes RGB pixels. The **screen controller** (`0xa800`…) cuts them into bytes and sends them to the panel. The panel keeps its own picture: nothing has to be sent again. The panel of
this camera, its commands and orientations: [../camera/screen.md](../camera/screen.md).

Our [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) works on the camera for one picture without overlays (M). The rest is read in the stock firmware, which draws its menus with overlays (F), and tried with
[rust-sdk/compositor](../../../rust-sdk/compositor/README.md) ([story](../../../re/compositor.md)), where M stands for what the program measured, or what was seen on the camera's screen (photographs of every page, 2026-12-26): `0x02030300`–`0x02030aff` for the controller, `0x0202e228`–`0x0202ef40` for the compositor.

There are no tiles, sprites nor scroll registers, and no palette for the main picture (the overlays have one): moving things are drawn by the program in the picture. A scroll can be had by moving the address of the picture.

## From picture to panel

**Main picture**: NV21, that is one byte of brightness a pixel, then for each 2 x 2 pixels one byte V and one byte U, in a plane of its own. Widths and heights are even; both planes and the bytes from line to line are multiples of 32. The stock driver has no field for another format (F), and none of the bits 4, 5, 6, 11, 12, 19 and 21 of `0xc818` gives one (M). With `0xc81c` = 0 instead of `707` the colours are gone (M): their strength? The stock firmware shows its pages without writing it (F), so it is not 0 after a reset (I).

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

Ratios in `0xc920` (across) and `0xc924` (down): (source << 16) / target. `0xc928` = size before, `0xc92c` = after (F, `0x0202ed60`). 40 words of filter from `0xc880`; the one stock table is at `0x0206ad54`.

**We have not made it enlarge or reduce anything**, and the stock firmware only ever asks for 1 to 1 (both callers, `0x02033a1c` and `0x02034c08`, F).

- `0xc820` is the size of what is read from memory. With the small size there, as the stock routine would have it, enlarging stops: bit 7 of `0xa804` comes, bit 0 of `0xc80c` never does (M).
- With the large size there, the transfer ends in the usual time (M), but the picture stays at its own size, and memory from around it fills the rest: 2, 3 and 1.5 times, one direction alone (M).
- To 1/2 with the small size in `0xc820`: a corner of the picture at its own size (M). To 1/3 and 1/4 it stops with the same error (M).
- To 1/2, 1/4 and less with the large size in `0xc820` the transfers end (M); what they show was not looked at (?).

So something is missing to turn it on, or these registers are not what their use suggests (?).

## `0xc818`, parts on

| Bit | Part | Known |
|---|---|---|
| 0 | main picture | F M |
| 1, 2 | overlays 0, 1 | F |
| 4 | main picture at the place in `0xc860` on a background | F |
| 7 | scaler | F M |
| 10:8 | order in which the pixels are read: turns and mirrors, below | F M |
| 11, 12 | 12 is cleared at the set-up. Either one: light blue comes out a little bluer | M, ? |
| 13 | colour adjustment by the four fields of `0xc838` | F I |
| 14 | gamma tables | F |
| 18:15 | output format: `a` for RGB565 | F M |
| 19 | something with `0xc864`, `0xc868`; with both left alone, no colours | M, ? |
| 20 | matrix `0xc86c`–`0xc878`, three rows of three numbers of 10 bits, then three of 5 bits | F I |
| 21, 31:22 | on, and a number, the sum of two of the panel's settings less one (`0x02034340`): a line? | ? |

**The order.** The addresses in `0xc828` and `0xc830` are those of the pixel read first, not of the picture; it may be the last byte of a line. The stock firmware's rule (`0x0203dd14`, F), for a picture of w x h, `pitch` bytes a line:

| Order | First pixel | Shows (M) |
|---|---|---|
| 0 | the first | as it is |
| 1 | (h − 1) `pitch` | top and bottom swapped |
| 2 | w − 1 | left and right swapped |
| 3 | both | turned by a half |
| 4 | w − 1 | **turned by a quarter to the left** |
| 5 | (h − 1) `pitch` | turned by a quarter to the right |
| 6 | no rule in the firmware; tried from the first | nothing usable, coloured bars |
| 7 | the firmware refuses it; tried from both | corners top left and bottom right swapped |

In the colour plane the same with h / 2 lines: the address is that of the last byte, w − 1, not of the last pair. **No order makes the transfer longer**: 386 to 388 ticks for a whole picture, landscape or in the panel's order (M). The order is for the main picture only:
overlays stay as they are (M, orders 3 and 4). The stock firmware does not use 4 and 5 here: it turns the picture with the [rotation engine](copy.md#rotation-engine), then sends it in the order 0 or 3 (`0x0203df68`, F).

### A landscape picture in the panel's order

What a tear-free picture needs, with neither the CPU nor a second buffer. Seen whole and upright (M), 11.8 ms (M), for 320 x 240 of a buffer with 448 bytes a line, the picture at a multiple of 64. With w = 320, h = 240 of the picture in memory:

| Register | Value | |
|---|---|---|
| panel | `36` = `00`, columns 0 to 239, lines 0 to 319 | its own order |
| `c810` | `013f00ef` | what goes out: (w − 1) << 16, h − 1 |
| `c820` | `00ef013f` | **as in memory**: (h − 1) << 16, w − 1 |
| `c824` | 0 | |
| `c828`, `c830` | luma + 319, chroma + 319 | the last byte of the first line of each |
| `c82c`, `c834` | bytes from line to line / 4 | as in memory |
| `c920`, `c924` | `10000` | |
| `c928`, `c92c` | `013f00ef` | **turned**, as `c810` |
| `c818` | `52481` | the usual `52081`, order 4 |
| `a840`, `a844`, `a848`, `a84c`, `a854` | 240, 320, 239, 319, `257ff` | what goes out |

It keeps up while the CPU reads, writes or copies the RAM as fast as it can (M, 30 pictures, no error). The rest as in the [table above](#from-picture-to-panel). With all three sizes as in memory only 240 of the 320 lines come, in wrong colours; with all three turned, stripes (M). **It slows the CPU's work on the memory down**: read across its lines, the picture keeps the RAM busy. While one goes out, turning 320 x 240 colour numbers into NV21 takes 12.5 ms in place of 8.4, and a game that sends every picture this way
went from 29 to 24.5 pictures a second (M, 2026-12-26, a buffer of 320 bytes a line at a multiple of 32; the picture itself was whole). With the [rotation engine](copy.md#rotation-engine) first, then order 0, the 8.4 ms stay and the game makes 27.5: that is what `Display::present` does.

What each way of sending takes from the CPU, in 512-byte pieces of work on the RAM a second while pictures go out one after the other (M, 2026-12-26, [log](../../../re/compositor/camera-2026-12-26-costs.log)):

| Going out | Reads | Writes | Copies | Multiplications, no memory |
|---|---|---|---|---|
| nothing | 66 700 | 52 800 | 32 100 | 59 400 |
| NV21, order 0, landscape or already turned | −2.5 % | −3 % | −3 % | 0 |
| NV21, order 4 | **−40 %** | **−40 %** | **−40 %** | 0 |
| an overlay of the whole screen, alone | −1 % | −1.3 % | −1.7 % | 0 |

**Overlays**: two (F). One byte a pixel, with a palette each.

| What | How | Known |
|---|---|---|
| Size, place, address, length | `0xc83c`–`0xc848`, `0xc84c`–`0xc858`. Length: up to a multiple of 8, less one | F M |
| Fit | **It has to lie inside of what goes out.** 256 wide in 240, each line starts 16 pixels late; at −8, −4 it does not show at all, though the stock routine takes signed places | M |
| Lines | follow each other with no gap: there is no register for a line's length | F |
| Palette | 256 words at `0x50000` for overlay 0, by the firmware's copy. For overlay 1: `0x50400` (the firmware has the odd `0x507de`, and never uses it) | F M |
| A palette word | RGB565 in the low half; byte 2: how opaque, 0 clear to 31 | F M |
| Packed data | runs, as the [block at `0xd000`](copy.md#block-at-0xd000) writes them. A byte `ff` in the last place of a word marks a run, so colour 255 is not to be used there. The compositor unpacks them by itself, in any overlay | F M |
| Options `0xc85c` | per overlay 16 bits, `2f` of them used; always 0 in the firmware. With `20` the overlay does not show; `08` and `0f` change nothing that we saw | F M, ? |
| Alone, without the main picture | bit 0 of `0xc818` off: the overlay on black. Seen at 72 x 56, and over the **whole screen**, whole and upright: 320 x 240 landscape, and 240 x 320 in the panel's order after the rotation engine. 216 x 320, as wide as DOOM's view: the transfers end as usual (M), not looked at yet. Driver: `lcd::send_colours_untorn` | M |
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

The panel refreshes itself from its memory, and tells when it starts over by its tearing line. A frame sent from that moment on, **in the panel's own order**, stays behind the refresh and shows no break. The [rotation engine](copy.md#rotation-engine) turns a landscape picture into that order in 1.3 ms, and the compositor's order 4 does it [while it sends](#a-landscape-picture-in-the-panels-order). There is no register with the line being refreshed: the event is all there is.

1. `0xa800` = `31`, `0xc800` = 3; clear event 4 (`0xa804` = `00901000`).
2. Wait for bit 4 of `0xa804`, at most 40 ms.
3. `0xa800` = `33`.

Or let the interrupt do step 3, as the stock firmware does. On this camera an event comes every 19.04 ms (M), and a full frame takes about 12.

## Single bytes

`0xa858` = byte, then wait for bit 31 of `0xa804`. Whether it is a command or data is a pin of the program's (PE2 here): the stock firmware waits about 200 loops after changing it. For set-up commands and small things; too slow for pictures.

## Set-up

Gates 25 and 7 open; `0x8348` 9:6 = 13; the pins ([../camera/board.md](../camera/board.md)); `0xa808` = 6 pulse length, `0xa80c` = `44` polarities, `0xa810` = `090000ff`, `0x887c` = `28` divider; the unused ones 0; `0xc804` = `f`, `0xc81c` = `707`, `0xc838` = `4000`; filter words; `0xa800` = `11`.
These numbers come with this panel and this bus.
