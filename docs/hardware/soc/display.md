# Screen: compositor and screen controller

Two peripherals in a row; together they are what other chips call a display or LCD controller with layers. The **compositor** (`0xc800`…) reads pictures from the RAM, scales the main one, lays overlays (OSD layers) on it, and makes RGB pixels. The **screen controller** (`0xa800`…), for a bus of the MCU or 8080 type, cuts them into bytes and sends them to the panel. The panel keeps its own picture: nothing has to be sent again. The panel of
this camera, its commands and orientations: [../camera/screen.md](../camera/screen.md).

Sending a picture, the orders, the overlays and the tearing-effect (TE) line were tried on the camera: M stands for what a test measured there or what was seen on its screen. F is what was only read in code.

There are no tiles, sprites nor scroll registers, and no palette for the main picture (the overlays have one): moving things are drawn by the program in the picture. A scroll can be had by moving the address of the picture.

## From picture to panel

**Main picture**: NV21, that is one byte of brightness (luma, Y) a pixel, then for each 2 x 2 pixels one byte V and one byte U, in a plane of its own. Widths and heights are even; both planes and the bytes from line to line (the stride, or pitch) are multiples of 32. No field for another format is known (F), and none of the bits 4, 5, 6, 11, 12, 19 and 21 of `COMP_PARTS` (`0xc818`) gives one (M). With `COMP_1C` (`0xc81c`) = 0 instead of `0x707` the colours are gone (M): their strength? Write `0x707`.

Sending a frame, engines idle (M):

| Step | Write |
|---|---|
| 1 | write the planes back from the data cache |
| 2 | to the panel, as [single bytes](#single-bytes): where the picture goes, then "write memory" as the **last** command; then the data line (PE2 on this camera) high, and left high until step 9 |
| 3 | `LCD_CON` (`0xa800`) = 0, `COMP_CON` (`0xc800`) = 0; `LCD_PND` (`0xa804`) = `00809f00` (clears events); `COMP_STA` (`0xc80c`) = 0 |
| 4 | `COMP_OSIZE` (`0xc810`) = `COMP_SIZE` (`0xc820`) = (h − 1) << 16, w − 1; planes in `COMP_YADR` (`0xc828`), `COMP_UVADR` (`0xc830`); line lengths / 4 in `COMP_YSTRIDE` (`0xc82c`), `COMP_UVSTRIDE` (`0xc834`) |
| 5 | scaler, 1 to 1: `COMP_XSCALE` (`0xc920`) = `COMP_YSCALE` (`0xc924`) = `0x10000`; `COMP_SCAISIZE` (`0xc928`) = `COMP_SCAOSIZE` (`0xc92c`) = (h − 1) << 16, w − 1, the same word as `COMP_OSIZE` |
| 6 | `COMP_PARTS` (`0xc818`) = `0x52081` |
| 7 | `LCD_WIDTH` (`0xa840`) w, `LCD_HEIGHT` (`0xa844`) h, `LCD_WIDTHM1` (`0xa848`) w − 1, `LCD_HEIGHTM1` (`0xa84c`) h − 1, `LCD_LEN` (`0xa854`) = 2 w h − 1; `LCD_PACK` (`0xa85c`) = `0x02100008`; `LCD_68` (`0xa868`) = `LCD_6C` (`0xa86c`) = 0 |
| 8 | `LCD_CON` = `0x11`, `COMP_CON` = 3, `LCD_CON` = `0x13`: it goes |
| 9 | done when bits 31 and 3 of `LCD_PND` and bit 0 of `COMP_STA` are all 1 |
| 10 | then write 0 to `COMP_STA`, and `0x00800800` to `LCD_PND` (it acknowledges event 3). Nothing else: `COMP_CON`, `COMP_PARTS` and the planes stay as they are, and the next frame starts again at step 1 |

**The data line must be high when step 8 starts the frame, and "write memory" must be the last thing the panel was told.** The screen controller sends the frame's bytes and nothing else: the line that tells the panel a
command from data is a pin of the program's, and stays as the program left it (F M, [below](#single-bytes)). Left low after the last command byte, every pixel byte is taken as a command, and a byte `0x01` among them is the panel's reset command (G). And a panel stops writing its
memory at the next command, whatever it is (G): a "display on" or any other command sent after "write memory" ends it, and the frame that follows goes nowhere. Send every other command before step 2.
Seen in an emulator only, which does what its author believed: with one command sent after "write memory" no pixel of the frame reached the panel's memory.

**Nothing shows until the backlight is lit**, which is not this peripheral's work: on this camera a bit of the PMIC, [../camera/screen.md](../camera/screen.md#backlight). The whole way from a reset panel to a
lit landscape picture, with every value: [../camera/screen.md](../camera/screen.md#a-picture-from-start-to-end), and as [a complete program in assembler](../camera/screen.md#the-program) that draws colour bars.

A full frame takes **11.8 ms** at this camera's bus speed, from step 8 to step 9 (M: 386 to 388 steps of the 32768 Hz timer). Sent one after the other, 165 go out in 2 s, 12.1 ms each with the steps between two (M). The CPU is free meanwhile. **Bit 7 of `COMP_PARTS` (`0xc818`), the scaler, is needed even at 1 to 1**: without it the rows come out scrambled, alternating between two misplaced copies of the picture (M).

## The scaler

Ratios in `COMP_XSCALE` (`0xc920`) (across) and `COMP_YSCALE` (`0xc924`) (down): (source << 16) / target. `COMP_SCAISIZE` (`0xc928`) = size before, `COMP_SCAOSIZE` (`0xc92c`) = size after, each laid out like `COMP_OSIZE` (`0xc810`) and `COMP_SIZE` (`0xc820`): (height − 1) << 16, width − 1 (F; `COMP_SIZE` is written with the same word as `COMP_SCAISIZE`). 40 words of filter coefficients from `COMP_COEF0` (`0xc880`), given [below](#set-up).

**It has not been made to enlarge or reduce anything**, and no code is known that asks it for more than 1 to 1 (F).

- `COMP_SIZE` (`0xc820`) is the size of what is read from memory. With the small size there, enlarging stops: bit 7 of `LCD_PND` (`0xa804`) comes, bit 0 of `COMP_STA` (`0xc80c`) never does (M).
- With the large size there, the transfer ends in the usual time (M), but the picture stays at its own size, and memory from around it fills the rest: 2, 3 and 1.5 times, one direction alone (M).
- To 1/2 with the small size in `COMP_SIZE`: a corner of the picture at its own size (M). To 1/3 and 1/4 it stops with the same error (M).
- To 1/2, 1/4 and less with the large size in `COMP_SIZE` the transfers end (M); what they show was not looked at (?).

So something is missing to turn it on, or these registers are not what their use suggests (?).

## `0xc818`, parts on

| Bit | Part | Known |
|---|---|---|
| 0 | main picture | F M |
| 1, 2 | overlays 0, 1 | F |
| 4 | main picture at the place in `COMP_BGPOS` (`0xc860`) on a background | F |
| 7 | scaler | F M |
| 10:8 | order in which the pixels are read: turns and mirrors, below | F M |
| 11, 12 | 12 is cleared at the set-up. Either one: light blue comes out a little bluer | M, ? |
| 13 | colour adjustment by the four fields of `COMP_ADJ` (`0xc838`) | F I |
| 14 | gamma tables | F |
| 18:15 | output format: `a` for RGB565 | F M |
| 19 | something with `COMP_64` (`0xc864`), `COMP_68` (`0xc868`); with both left alone, no colours | M, ? |
| 20 | matrix `0xc86c`–`0xc878`, three rows of three numbers of 10 bits, then three of 5 bits | F I |
| 21, 31:22 | on, and a number: a line? | ? |

**The order.** The addresses in `COMP_YADR` (`0xc828`) and `COMP_UVADR` (`0xc830`) are those of the pixel read first, not of the picture; it may be the last byte of a line. For a picture of w x h, `pitch` bytes a line (F for the rule):

| Order | First pixel | Shows (M) |
|---|---|---|
| 0 | the first | as it is |
| 1 | (h − 1) `pitch` | top and bottom swapped |
| 2 | w − 1 | left and right swapped |
| 3 | both | turned by a half |
| 4 | w − 1 | **turned by a quarter to the left** |
| 5 | (h − 1) `pitch` | turned by a quarter to the right |
| 6 | no rule known; tried from the first | nothing usable, coloured bars |
| 7 | no rule known; tried from both | corners top left and bottom right swapped |

In the colour plane the same with h / 2 lines: the address is that of the last byte, w − 1, not of the last pair. **No order makes the transfer longer**: 386 to 388 ticks for a whole picture, landscape or in the panel's order (M). The order is for the main picture only:
overlays stay as they are (M, orders 3 and 4). The other way to the same end: turn the picture with the [rotation engine](copy.md#rotation-engine), then send it in the order 0 or 3.

### A landscape picture in the panel's order

What a tear-free picture needs, with neither the CPU nor a second buffer. Seen whole and upright (M), 11.8 ms (M), for 320 x 240 of a buffer with 448 bytes a line, the picture at a multiple of 64. With w = 320, h = 240 of the picture in memory:

| Register | Value | |
|---|---|---|
| panel | `0x36` = `0x00`, columns 0 to 239, lines 0 to 319 | its own order |
| `COMP_OSIZE` (`0xc810`) | `013f00ef` | what goes out: (w − 1) << 16, h − 1 |
| `COMP_SIZE` (`0xc820`) | `00ef013f` | **as in memory**: (h − 1) << 16, w − 1 |
| `COMP_POS` (`0xc824`) | 0 | |
| `COMP_YADR` (`0xc828`), `COMP_UVADR` (`0xc830`) | luma + 319, chroma + 319 | the last byte of the first line of each |
| `COMP_YSTRIDE` (`0xc82c`), `COMP_UVSTRIDE` (`0xc834`) | bytes from line to line / 4 | as in memory |
| `COMP_XSCALE` (`0xc920`), `COMP_YSCALE` (`0xc924`) | `0x10000` | |
| `COMP_SCAISIZE` (`0xc928`), `COMP_SCAOSIZE` (`0xc92c`) | `013f00ef` | **turned**, as `COMP_OSIZE` |
| `COMP_PARTS` (`0xc818`) | `0x52481` | the usual `0x52081`, order 4 |
| `LCD_WIDTH` (`0xa840`), `LCD_HEIGHT` (`0xa844`), `LCD_WIDTHM1` (`0xa848`), `LCD_HEIGHTM1` (`0xa84c`), `LCD_LEN` (`0xa854`) | 240, 320, 239, 319, `257ff` | what goes out |

It keeps up while the CPU reads, writes or copies the RAM as fast as it can (M, 30 pictures, no error). The rest as in the [table above](#from-picture-to-panel). With all three sizes as in memory only 240 of the 320 lines come, in wrong colours; with all three turned, stripes (M). **It slows the CPU's work on the memory down**: read across its lines, the picture keeps the RAM busy. While one goes out, turning 320 x 240 colour numbers into NV21 takes 12.5 ms in place of 8.4, and a game that sends every picture this way
went from 29 to 24.5 pictures a second (M, a buffer of 320 bytes a line at a multiple of 32; the picture itself was whole). With the [rotation engine](copy.md#rotation-engine) first, then order 0, the 8.4 ms stay and the game makes 27.5.

What each way of sending takes from the CPU, in 512-byte pieces of work on the RAM a second while pictures go out one after the other (M):

| Going out | Reads | Writes | Copies | Multiplications, no memory |
|---|---|---|---|---|
| nothing | 66 700 | 52 800 | 32 100 | 59 400 |
| NV21, order 0, landscape or already turned | −2.5 % | −3 % | −3 % | 0 |
| NV21, order 4 | **−40 %** | **−40 %** | **−40 %** | 0 |
| an overlay of the whole screen, alone | −1 % | −1.3 % | −1.7 % | 0 |

**Overlays**: two (F). One byte a pixel, with a palette each.

| What | How | Known |
|---|---|---|
| Size | `COMP_OV0SIZE` (`0xc83c`) (overlay 0), `COMP_OV1SIZE` (`0xc84c`) (overlay 1): (h − 1) << 16, w − 1 | M |
| Place | `COMP_OV0POS` (`0xc840`), `COMP_OV1POS` (`0xc850`): y << 16, x, on what goes out | M |
| Address | `COMP_OV0ADR` (`0xc844`), `COMP_OV1ADR` (`0xc854`): the first byte | M |
| Length | `COMP_OV0LEN` (`0xc848`), `COMP_OV1LEN` (`0xc858`): the number of bytes, rounded up to a multiple of 8, less one | M |
| On | bits 1 and 2 of `COMP_PARTS` (`0xc818`), with the rest of the value as for a picture | M |
| Fit | **It has to lie inside of what goes out.** 256 wide in 240, each line starts 16 pixels late; at −8, −4 it does not show at all | M |
| Lines | follow each other with no gap: there is no register for a line's length | F |
| Palette | 256 words of plain memory at `0x50000` for overlay 0, at `0x50400` for overlay 1 | M |
| A palette word | RGB565 in the low half; byte 2: how opaque (alpha), 0 clear to 31 | F M |
| Packed data | runs, as the [run-length encoder](copy.md#run-length-encoder-at-0xd000) at `0xd000` writes them. A byte `ff` in the last place of a word marks a run, so colour 255 is not to be used there. The compositor unpacks them by itself, in any overlay | F M |
| Options `COMP_5C` (`0xc85c`) | per overlay 16 bits, `2f` of them used; write 0. With `0x20` the overlay does not show; `0x08` and `0f` change nothing that was seen | F M, ? |
| Alone, without the main picture | bit 0 of `COMP_PARTS` off: the overlay on black. Seen at 72 x 56, and over the **whole screen**, whole and upright: 320 x 240 landscape, and 240 x 320 in the panel's order after the rotation engine. 216 x 320, as wide as DOOM's view: the transfers end as usual (M), not looked at yet. Driver: `lcd::send_colours_untorn` | M |
| Time | none: a whole picture takes 11.8 ms with, without, or only an overlay | M |

**Gamma**: three tables of 512 bytes at `0x50800`, `0x50a00`, `0x50c00` (red, green, blue by their order, I).

**Background**: colour in `COMP_BG` (`0xc814`), 8 bits each.

## The controller's events

`LCD_PND` (`0xa804`): bits 0 to 4 say what happened, writing bit 8 + n acknowledges n, bit 16 + n lets it interrupt (line 4).

| n | Event | Known |
|---|---|---|
| 0, 1, 2 | not known | ? |
| 3 | the frame is sent | M |
| 4 | the panel's TE line went up | M |
| 7 (acknowledged by 15) | an error: the compositor stopped before it had given all the pixels | M (enlarging with a wrong size) |
| 31 | ready for the next byte (state, not an event) | M |

`LCD_CON` (`0xa800`): 0 on; 1 send the frame; 4 on while in use; 5 look at the TE line; 6 another option of it.

## Tearing, or when to send

The panel refreshes itself from its memory, and tells when it starts over by its tearing-effect (TE) line. A frame sent from that moment on, **in the panel's own order**, stays behind the refresh and shows no break. The [rotation engine](copy.md#rotation-engine) turns a landscape picture into that order in 1.3 ms, and the compositor's order 4 does it [while it sends](#a-landscape-picture-in-the-panels-order). There is no register with the line being refreshed: the event is all there is.

1. `LCD_CON` (`0xa800`) = `0x31`, `COMP_CON` (`0xc800`) = 3; clear event 4 (`LCD_PND` (`0xa804`) = `0x00901000`).
2. Wait for bit 4 of `LCD_PND`, at most 40 ms.
3. `LCD_CON` = `0x33`.

Or let the interrupt of event 4 (line 4) do step 3. On this camera an event comes every 19.04 ms (M), and a full frame takes 11.8.

**The first wait is not a whole period**: it ends at the panel's next pulse, which may be a moment or 19 ms away. Only from one event to the next is it 19.04 ms. An event acknowledged comes back at the next pulse and not before; one left unacknowledged from earlier is still there, which is why step 1 clears it.

### Example: the next frame, at the TE event

The picture in memory has changed and is sent again, from the moment the panel starts its refresh. It takes as given all of [the program of camera/screen.md](../camera/screen.md#the-program), which has run up to its last loop: the set-up, a first frame
(whose sizes and addresses of steps 4 to 7 still stand), its macros and its routines `panel_command`, `panel_data` and `pe2_high`.

```
#   here: the two planes written back from the data cache, if it is on (cpu.md)
    l.addi  r3, r0, 0x2a            # "From picture to panel", 2: where the picture goes: columns 0 to 319,
    l.jal   panel_command
    l.addi  r3, r0, 0x00
    l.jal   panel_data
    l.addi  r3, r0, 0x00
    l.jal   panel_data
    l.addi  r3, r0, 0x01
    l.jal   panel_data
    l.addi  r3, r0, 0x3f
    l.jal   panel_data
    l.addi  r3, r0, 0x2b            #    lines 0 to 239,
    l.jal   panel_command
    l.addi  r3, r0, 0x00
    l.jal   panel_data
    l.addi  r3, r0, 0x00
    l.jal   panel_data
    l.addi  r3, r0, 0x00
    l.jal   panel_data
    l.addi  r3, r0, 0xef
    l.jal   panel_data
    l.addi  r3, r0, 0x2c            #    "write memory", the last command,
    l.jal   panel_command
    l.jal   pe2_high                #    and the data line high
    wr      LCD_CON, 0              # 3
    wr      COMP_CON, 0
    wr      LCD_PND, 0x00809f00
    wr      COMP_STA, 0
    wr      LCD_CON, LCD_CON_EN | LCD_CON_USE | LCD_CON_TE # "Tearing", 1: in place of step 8
    wr      COMP_CON, COMP_CON_EN | COMP_CON_START
    wr      LCD_PND, LCD_PND_CLRTE | LCD_PND_TEIE | LCD_PND_B23 #    event 4 cleared
1:  l.mfspr r3, r0, LCD_PND         # 2: wait for bit 4; give this wait an end, 40 ms
    l.andi  r3, r3, LCD_PND_TE
    l.sfeqi r3, 0
    l.bf    1b
    wr      LCD_CON, LCD_CON_EN | LCD_CON_SEND | LCD_CON_USE | LCD_CON_TE # 3: it goes
    li      r4, 0x80000008          # 9: bits 31 and 3 of LCD_PND, then bit 0 of COMP_STA
2:  l.mfspr r3, r0, LCD_PND
    l.and   r3, r3, r4
    l.sfne  r3, r4
    l.bf    2b
3:  l.mfspr r3, r0, COMP_STA
    l.andi  r3, r3, COMP_STA_DONE
    l.sfeqi r3, 0
    l.bf    3b
    wr      COMP_STA, 0             # 10
    wr      LCD_PND, LCD_PND_CLRFRAME | LCD_PND_B23
```

Run in an emulator of this camera, put before the last loop of that program, after a black band was
drawn into its picture: the band was on the screen, the frame having started at the emulator's next
TE event, a part of a period after the wait began (4.5 ms in one run, 13.1 ms in another), and the
log had no complaint.
**Run on the camera** in the same place: the band was on the screen.

## Single bytes

`LCD_DATA` (`0xa858`) = byte, then wait for bit 31 of `LCD_PND` (`0xa804`). Whether it is a command or data is a pin of the program's (PE2 here: 0 command, 1 data): wait about 200 `l.nop` after changing it (F M). For set-up commands and small things; too slow for pictures.

## Set-up

In this order (M: the screen works after exactly this, on a camera whose pins were already routed; F for the routing of step 2, which is what the cameras as sold do. The numbers come with this panel and this bus):

| Step | Write |
|---|---|
| 1 | clear bits 25 and 7 of `CLK_GAT0` (`0x8840`) |
| 2 | the pins: `PMUX_CON2` (`0x8348`) bits 9:6 = 13; then the bits of the table below. PE2 is then still driven by the program through its level bit, bit 2 of `GPIOE` (`0x8010`), although its bit in `GPIOE_FEN` (`0x8110`) is set like the others (F M) |
| 3 | `LCD_PND` (`0xa804`) = `00809f00`; `LCD_PULSE` (`0xa808`) = 6; `LCD_0C` (`0xa80c`) = `0x44`; `LCD_10` (`0xa810`) = `090000ff`; `CLK_LCDDIV` (`0x887c`) = `0x28` |
| 4 | `LCD_14` (`0xa814`), `LCD_18` (`0xa818`), … `LCD_38` (`0xa838`) (ten registers), `LCD_60` (`0xa860`), `LCD_64` (`0xa864`) = 0 |
| 5 | `COMP_04` (`0xc804`) = `f`; `COMP_08` (`0xc808`), `COMP_STA` (`0xc80c`), `COMP_BG` (`0xc814`) = 0; `COMP_1C` (`0xc81c`) = `0x707`; `COMP_POS` (`0xc824`) = 0; `COMP_ADJ` (`0xc838`) = `0x4000`; `COMP_OV0SIZE` (`0xc83c`), `COMP_OV0POS` (`0xc840`), … `COMP_MAT3` (`0xc878`) (sixteen registers) = 0 |
| 6 | the 40 filter words to `COMP_COEF0` (`0xc880`), `COMP_COEF1` (`0xc884`), … `COMP_COEF39` (`0xc91c`) |
| 7 | `LCD_CON` (`0xa800`) = `0x11` |
| 8 | the panel: its reset line, then its commands as single bytes ([../camera/screen.md](../camera/screen.md#set-up)) |

The pins of step 2. **Each bank has its own registers**, at the address of [bank A's](gpio.md#registers-of-a-bank) + 8 for bank C and + `0x10` for bank E:

| Pins | Mask | In use: set | Direction: clear for an output, set for an input | Peripheral: set |
|---|---|---|---|---|
| PC5–PC12, the eight data lines | `0x1fe0` | `GPIOC_USE` (`0x8388`) | `GPIOC_DIR` (`0x8048`): clear | `GPIOC_FEN` (`0x8108`) |
| PE1, PE2, PE4, outputs | `0x16` | `GPIOE_USE` (`0x8390`) | `GPIOE_DIR` (`0x8050`): clear | `GPIOE_FEN` (`0x8110`) |
| PE3, the TE line, an input | `0x08` | `GPIOE_USE` | `GPIOE_DIR`: set | `GPIOE_FEN` |

The filter words: 0 to 15 and 24 to 39 are `0x40000000` and `0x00000000` by turns, beginning with `0x40000000`; 16 to 23 are

```
00004000 ff083efb fc123af8 fa1e31f7 f82729f8 f7311efa f83a12fc fb3e08ff
```

(F for the eight; M: pictures are right with the forty. Whether a picture at 1 to 1 comes out right with them left at zero was not tried: write them.) The pin steps are known from one camera state only: whether PE2's level still reaches the pin with its bit in `GPIOA_FEN` (`0x8100`) set on every chip was not looked into; it does here.

**Sources.** [The scaler's bit on another camera](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/display-dma.md), by [matu6968](https://github.com/matu6968/appotech-sdk); [What the compositor, the rotation engine and the overlays were seen to do, with the logs](../../../re/compositor.md); [how long a frame takes](../../../re/interrupts.md); [the screen's pins](../../../re/screen-pins.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
