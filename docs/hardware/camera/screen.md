# Screen

A panel of 240 x 320 pixels with an **NV3030B** controller, 8-bit bus, RGB565. How the chip sends pictures to it: [soc/display.md](../soc/display.md).

**Datasheet**: [NV3030B, version 0.6, January 2022](https://download.kamami.pl/p1190049-NV3030B_datasheet_V0.6_20220118.pdf) (246 pages, on a shop's site; its pages say "Confidential Information": link to it, no copy here). What is marked **G** below is from it, not tried on the camera.

## Orientation

Held normally, the camera is landscape, 320 across. The panel is mounted on its side: its origin is at the **top right**, its axis of 240 goes down and its axis of 320 from right to left (M).

| Command `36` | Pixels are sent | Size | Use |
|---|---|---|---|
| `00` | in the panel's own order: from the top right, down, then the next column to the left | 240 x 320 | free of tearing |
| `a0` | as one reads, left to right and top to bottom | 320 x 240 | simple; a break can show in moving pictures |

To avoid the break, turn the picture in RAM (by the CPU or the [rotation engine](../soc/copy.md#rotation-engine)) and send it with `00`, from the tearing-effect (TE) event. It need not start at the event: writing takes 11.8 ms and a refresh 19.04, so one that starts 7.3 ms or more after it is not crossed either (M: games sent this way show no tearing, also with the picture turned by the rotation engine and the sending started by a timer).

## Commands used

| Command | Data | What |
|---|---|---|
| `11` | | out of sleep; the driver then waits 200 ms |
| `20` | | not inverted: **use this one**, with `0xa85c` = `02100008`. (`21`, inverted, goes with bit 31 of `0xa85c` set, which inverts the other way: the cameras as sold do that) |
| `29` | | on |
| `2a`, `2b` | first and last, 16 bits each, high byte first | columns, rows, **counted in the order chosen by `36`**: with `00`, `2a` = 0 to 239 (`00 00 00 ef`) and `2b` = 0 to 319 (`00 00 01 3f`); with `a0`, `2a` = 0 to 319 and `2b` = 0 to 239 |
| `2c` | pixels | write. Through the compositor (display layers) the pixels come as they should. Sent as single bytes: high byte of the RGB565 word first, by the datasheet (G, not tried) |
| `35` | `00` | tearing-effect (TE) line on |
| `36` | see above | order |
| `3a` | `55` | RGB565 |

## Set-up

After the chip's side is set up ([soc/display.md](../soc/display.md#set-up)):

1. **Reset line**, which is not a pin of the banks. Each level is several writes, in this order:
   - **high**, three writes: set bits 1:0 of `0x886c`; then clear bit 8 of `0x8874`; then `0x886c` = (old & ~`38000400`) | `10000400`: bit 10 is the line, and field 29:27 = 2 goes with it (F: the value the cameras as sold write there, probably the line's level, I; other values not tried);
   - **low**, two writes: clear bit 10 of `0x886c`; then set bit 8 of `0x8874`.

   High for 50 ms, low for 100 ms, high for 50 ms (M).
2. The commands below, as [single bytes](../soc/display.md#single-bytes): PE2 low for the command byte, high for its data.
3. A picture; then the backlight ([power.md](#backlight)). The panel keeps its picture memory over a reset (M): lit too early, it shows the last program's picture.

Command, then its data bytes, in this order (F: the maker's settings for this panel, as the cameras as sold send them, but for `20` in place of `21`; M: the screen is right with them):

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

Whether the panel shows a right picture with fewer of them was not tried: send them all. They are voltages, gamma, timings and the refresh (below). The datasheet describes them (G) but for `df`, which it does not list; they were not gone through one by one. `36` is sent again whenever the order changes.

## Timing

| What | Value | Known |
|---|---|---|
| Panel's own refresh, from one TE event to the next | 624 / 32768 s = 19.04 ms, 52.5 Hz | M |
| The TE line's pulse, high | 1.0 to 1.3 ms; low during sleep, and off after a reset until command `35` | G |
| Sending a full frame | 11.8 ms ([soc/display.md](../soc/display.md#from-picture-to-panel)); 12.1 ms from one to the next when they follow each other | M |
| Line being refreshed | command `45` returns it, but [cannot be read](#reading-back); the time since the TE event stands for it | G M |

The refresh is the panel's own clock's, and can be set (G, not tried): command `b1`, three bytes, extra clocks in a line, extra lines in a refresh, divider of the clock; `b5`, the blanking around the picture. The table above sends `0f 02 04` and `02 02 0a 14`, the datasheet's values after a reset: 52.5 Hz is what this panel does with those.

So a full frame fits in each refresh, with some 7 ms to spare.

## Backlight

Bit 6 of register `54` of the [PMIC](power.md#registers). On or off: no steps are known. Turn it off for real rest: the panel's own sleep was not tried.

## Reading back

Not possible with the pins that are known. The controller has a read line, and commands that answer: its identity `04`, its state `09`, the line being refreshed
`45` (G). None of the screen's known pins is that line, and after such a command nothing drives the data lines (M). Where the
read line goes is not known. No command to read the picture memory back is in the datasheet's list. The panel's touch or brightness sensors: none known.

**Sources.** [The screen's pins and the attempt to read back](../../../re/screen-pins.md); [frame times](../../../re/interrupts.md); [the panel's record in the flash of the cameras as sold](../../../re/stock-flash.md).
