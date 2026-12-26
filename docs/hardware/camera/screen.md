# Screen

A panel of 240 x 320 pixels with an **NV3030B** controller, 8-bit bus, RGB565. How the chip sends pictures to it: [soc/display.md](../soc/display.md).

**Datasheet**: [NV3030B, version 0.6, January 2022](https://download.kamami.pl/p1190049-NV3030B_datasheet_V0.6_20220118.pdf) (246 pages, on a shop's site; its pages say "Confidential Information": link to it, no copy here). What is marked **G** below is from it, not tried on the camera.

## Orientation

Held normally, the camera is landscape, 320 across. The panel is mounted on its side: its origin is at the **top right**, its axis of 240 goes down and its axis of 320 from right to left (M).

| Command `0x36` | Pixels are sent | Size | Use |
|---|---|---|---|
| `0x00` | in the panel's own order: from the top right, down, then the next column to the left | 240 x 320 | free of tearing |
| `a0` | as one reads, left to right and top to bottom | 320 x 240 | simple; a break can show in moving pictures |

To avoid the break, turn the picture in RAM (by the CPU or the [rotation engine](../soc/copy.md#rotation-engine)) and send it with `0x00`, from the tearing-effect (TE) event. It need not start at the event: writing takes 11.8 ms and a refresh 19.04, so one that starts 7.3 ms or more after it is not crossed either (M: games sent this way show no tearing, also with the picture turned by the rotation engine and the sending started by a timer).

## Commands used

| Command | Data | What |
|---|---|---|
| `0x11` | | out of sleep; the driver then waits 200 ms |
| `0x20` | | not inverted: **use this one**, with `0xa85c` = `0x02100008`. (`0x21`, inverted, goes with bit 31 of `0xa85c` set, which inverts the other way: the cameras as sold do that) |
| `0x29` | | on |
| `2a`, `2b` | first and last, 16 bits each, high byte first | columns, rows, **counted in the order chosen by `0x36`**: with `0x00`, `2a` = 0 to 239 (`00 00 00 ef`) and `2b` = 0 to 319 (`00 00 01 3f`); with `a0`, `2a` = 0 to 319 and `2b` = 0 to 239 |
| `2c` | pixels | write memory. **The last command before a frame**: any command after it ends the writing (G), so `0x29`, `0x36` and the rest come before `2a`. PE2 must be high again before the frame starts. Through the compositor (display layers) the pixels come as they should. Sent as single bytes: high byte of the RGB565 word first, by the datasheet (G, not tried) |
| `0x35` | `0x00` | tearing-effect (TE) line on |
| `0x36` | see above | order |
| `3a` | `0x55` | RGB565 |

## Set-up

After the chip's side is set up ([soc/display.md](../soc/display.md#set-up)):

1. **Reset line**, which is not a pin of the banks. Each level is several writes, in this order:
   - **high**, three writes: set bits 1:0 of `0x886c`; then clear bit 8 of `0x8874`; then `0x886c` = (old & ~`0x38000400`) | `0x10000400`: bit 10 is the line, and field 29:27 = 2 goes with it (F: the value the cameras as sold write there, probably the line's level, I; other values not tried);
   - **low**, two writes: clear bit 10 of `0x886c`; then set bit 8 of `0x8874`.

   High for 50 ms, low for 100 ms, high for 50 ms (M).
2. The commands below, as [single bytes](../soc/display.md#single-bytes): PE2 low for the command byte, high for its data.
3. A picture ([from start to end](#a-picture-from-start-to-end)); then the [backlight](#backlight). The panel keeps its picture memory over a reset (M): lit too early, it shows the last program's picture.

Command, then its data bytes, in this order (F: the maker's settings for this panel, as the cameras as sold send them, but for `0x20` in place of `0x21`; M: the screen is right with them):

```
fd 06 08
61 07 04
62 00 04 40
65 08 10 21
66 08 10 21
67 21 40
68 9f 30 2a 21
b1 0f 02 04
b4 01
b5 02 02 0a 14
b6 44 00 9f 00 02
e6 00 ff
e7 01 04 03 03 00 12
e8 00 50 00
ec 52
df 11
e0 04 05 0c 0f 0e 10 0f 16
e3 16 10 10 0d 0e 09 04 05
e1 2f 76
e4 75 2f
e2 26 1f 23 36 38 3f
e5 3f 3a 36 20 27 26
f6 01 30
f1 01 01 02
fd fa fc
3a 55
35 00
36 00
11          then wait 200 ms
20
29          then wait 10 ms
```

Whether the panel shows a right picture with fewer of them was not tried: send them all. They are voltages, gamma, timings and the refresh (below). The datasheet describes them (G) but for `df`, which it does not list; they were not gone through one by one. `0x36` is sent again whenever the order changes.

## Timing

| What | Value | Known |
|---|---|---|
| Panel's own refresh, from one TE event to the next | 624 / 32768 s = 19.04 ms, 52.5 Hz | M |
| The TE line's pulse, high | 1.0 to 1.3 ms; low during sleep, and off after a reset until command `0x35` | G |
| Sending a full frame | 11.8 ms ([soc/display.md](../soc/display.md#from-picture-to-panel)); 12.1 ms from one to the next when they follow each other | M |
| Line being refreshed | command `0x45` returns it, but [cannot be read](#reading-back); the time since the TE event stands for it | G M |

The refresh is the panel's own clock's, and can be set (G, not tried): command `b1`, three bytes, extra clocks in a line, extra lines in a refresh, divider of the clock; `b5`, the blanking around the picture. The table above sends `0f 02 04` and `02 02 0a 14`, the datasheet's values after a reset: 52.5 Hz is what this panel does with those.

So a full frame fits in each refresh, with some 7 ms to spare.

## A picture from start to end

A landscape picture of 320 x 240 as one reads it, the simple way (`0x36` = `a0`). The picture is NV21 in the PSRAM: 320 x 240 bytes of brightness at an address L, 320 x 120 bytes of colour at an address C (V, U, V, U…; all `0x80` is
grey), both multiples of 32, written back from the data cache if it is on. Each step is M or F on its own page. **The sequence as a whole, written from these pages alone, was run in an emulator only**: it gave the
picture, upright and whole, and a black screen without step 7. The emulator's panel does not need the maker's settings of step 3, so those were not put to the test there.

1. The chip's side: steps 1 to 7 of [soc/display.md, "Set-up"](../soc/display.md#set-up).
2. The reset line: high 50 ms, low 100 ms, high 50 ms ([Set-up](#set-up) below, step 1).
3. The table of commands of [Set-up](#set-up), with **`0x36` = `a0`** in place of `36 00`, the waits after `0x11` and `0x29` included. PE2 low for each command byte, high for its data bytes, about 200 `l.nop` after each change.
4. Where the picture goes, then "write memory", **and no command after it**: `2a` with `00 00 01 3f` (columns 0 to 319), `2b` with `00 00 00 ef` (lines 0 to 239), `2c`.
5. PE2 high: set bit 2 of `0x8010`; about 200 `l.nop`. It stays high until the frame is sent.
6. The frame, steps 3 to 10 of [soc/display.md, "From picture to panel"](../soc/display.md#from-picture-to-panel) with w = 320 and h = 240. Written out, in this order:

| Register | Value |
|---|---|
| `0xa800`, `0xc800` | 0 |
| `0xa804` | `00809f00` |
| `0xc80c` | 0 |
| `0xc810`, `0xc820` | `00ef013f`: (240 − 1) << 16, 320 − 1 |
| `0xc828`, `0xc830` | L, C |
| `0xc82c`, `0xc834` | 80 (decimal): 320 bytes a line / 4 |
| `0xc920`, `0xc924` | `0x10000` |
| `0xc928`, `0xc92c` | `00ef013f` |
| `0xc818` | `0x52081` |
| `0xa840`, `0xa844`, `0xa848`, `0xa84c` | 320, 240, 319, 239 (decimal) |
| `0xa854` | `257ff`: 2 x 320 x 240 − 1 |
| `0xa85c` | `0x02100008` |
| `0xa868`, `0xa86c` | 0 |
| `0xa800`, then `0xc800`, then `0xa800` | `0x11`, 3, `0x13`: it goes |
| wait | until bits 31 and 3 of `0xa804` and bit 0 of `0xc80c` are all 1 |
| `0xc80c`, then `0xa804` | 0, `0x00800800` |

7. The backlight: [below](#backlight).

For the next picture: steps 4 to 6 again. The waits of steps 2 and 3 add up to 410 ms: feed the watchdog on the way. The same picture in the panel's own order, free of tearing, with `0x36` = `0x00`:
[soc/display.md, "A landscape picture in the panel's order"](../soc/display.md#a-landscape-picture-in-the-panels-order), which changes steps 3, 4 and 6 only (also run in the emulator: the same picture).

## Backlight

Bit 6 of register `0x54` of the [PMIC](power.md#registers), which is reached by [a bus of its own](power.md#the-bus): read the register (send `0x54`, then 0, and read the answer), set bit 6 (`0x40`) in what was read, write it back (send `0x55`, then
the value). **Until then the screen is dark**, whatever was sent to the panel (M). On or off: no steps are known. Turn it off for real rest: the panel's own sleep was not tried.

## Reading back

Not possible with the pins that are known. The controller has a read line, and commands that answer: its identity `0x04`, its state `0x09`, the line being refreshed
`0x45` (G). None of the screen's known pins is that line, and after such a command nothing drives the data lines (M). Where the
read line goes is not known. No command to read the picture memory back is in the datasheet's list. The panel's touch or brightness sensors: none known.

**Sources.** [The screen's pins and the attempt to read back](../../../re/screen-pins.md); [frame times](../../../re/interrupts.md); [the panel's record in the flash of the cameras as sold](../../../re/stock-flash.md).
