# Screen

A panel of 240 x 320 pixels with an **NV3030B** controller, 8-bit bus, RGB565. How the chip sends pictures to it: [soc/display.md](../soc/display.md). Ours: [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) (M).

**Datasheet**: [NV3030B, version 0.6, January 2022](https://download.kamami.pl/p1190049-NV3030B_datasheet_V0.6_20220118.pdf) (246 pages, on a shop's site; its pages say "Confidential Information": link to it, no copy here). What is marked **G** below is from it, not tried on the camera.

## Orientation

Held normally, the camera is landscape, 320 across. The panel is mounted on its side: its origin is at the **top right**, its axis of 240 goes down and its axis of 320 from right to left (M).

| Command `36` | Pixels are sent | Size | Use |
|---|---|---|---|
| `00` | in the panel's own order: from the top right, down, then the next column to the left | 240 x 320 | free of tearing |
| `a0` | as one reads, left to right and top to bottom | 320 x 240 | simple; a break can show in moving pictures |

To avoid the break, turn the picture in RAM (by the CPU or the [rotation engine](../soc/copy.md#rotation-engine)) and send it with `00`, from the tearing event. It need not start at the event: writing takes 12 ms and a refresh 19, so one that starts 7 ms or more after it is not crossed either (`lcd::send_untorn`; DOOM on the camera, no tearing seen, owner, 2026-12-25; Sunday Drive, turned by the rotation engine and started by a timer, the same, 2026-12-26).

## Commands used

| Command | Data | What |
|---|---|---|
| `11` | | out of sleep; the driver then waits 200 ms |
| `20` | | not inverted: **use this one**. The stock table has `21`, right for its own pictures but not for pixels sent by the CPU |
| `29` | | on |
| `2a`, `2b` | first and last, 16 bits each, high byte first | columns, rows |
| `2c` | pixels | write |
| `35` | `00` | tearing line on |
| `36` | see above | order |
| `3a` | `55` | RGB565 |

The others of the set-up table (31 commands with those above, flash `0x7e884`; copied in lcd.rs) are the maker's settings: voltages, gamma, timings, refresh (below). The datasheet describes them (G) but for `df`, which it does not list; we have not gone through them one by one.

**Set-up**: reset line high, low, high, with 50, 100 and 50 ms (stock: 10, 10, 50, 200, 50); the table; then the backlight, once a picture is in place. The panel keeps its picture memory over a reset (M): lit too early, it shows the last program's picture.

## Timing

| What | Value | Known |
|---|---|---|
| Panel's own refresh, from one tearing event to the next | 624 / 32768 s = 19.04 ms, 52.5 Hz | M |
| The tearing line's pulse, high | 1.0 to 1.3 ms; low during sleep, and off after a reset until command `35` | G |
| Sending a full frame | 12.1 ms: 165 one after the other in 2 s ([interrupts.md](../../../re/interrupts.md)). A game's log says 14.3 with the program's own delays ([drive](../../../rust-sdk/drive/README.md)) | M |
| Line being refreshed | command `45` returns it, but [cannot be read](#reading-back); the time since the tearing event stands for it | G M |

The refresh is the panel's own clock's, and can be set (G, not tried): command `b1`, three bytes, extra clocks in a line, extra lines in a refresh, divider of the clock; `b5`, the blanking around the picture. The stock table, and ours, send `0f 02 04` and `02 02 0a 14`, the datasheet's values after a reset: 52.5 Hz is what this panel does with those.

So a full frame fits in each refresh, with some 7 ms to spare.

## Backlight

Bit 6 of register `54` of the [power chip](power.md#registers). On or off: no steps are known. Turn it off for real rest: the panel's own sleep was not tried.

## Reading back

Not possible with the pins we know. The controller has a read line, and commands that answer: its identity `04`, its state `09`, the line being refreshed
`45` (G). None of the screen's known pins is that line, and after such a command nothing drives the data lines ([how it was tried](../../../re/screen-pins.md), M). Where the
read line goes is not known. No command to read the picture memory back is in the datasheet's list. The panel's touch or brightness sensors: none known.
