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
| `0x20` | | not inverted: **use this one**, with `LCD_PACK` (`0xa85c`) = `0x02100008`. (`0x21`, inverted, goes with bit 31 of `LCD_PACK` set, which inverts the other way: the cameras as sold do that) |
| `0x29` | | on |
| `2a`, `2b` | first and last, 16 bits each, high byte first | columns, rows, **counted in the order chosen by `0x36`**: with `0x00`, `2a` = 0 to 239 (`00 00 00 ef`) and `2b` = 0 to 319 (`00 00 01 3f`); with `a0`, `2a` = 0 to 319 and `2b` = 0 to 239 |
| `2c` | pixels | write memory. **The last command before a frame**: any command after it ends the writing (G), so `0x29`, `0x36` and the rest come before `2a`. PE2 must be high again before the frame starts. Through the compositor (display layers) the pixels come as they should. Sent as single bytes: high byte of the RGB565 word first, by the datasheet (G, not tried) |
| `0x35` | `0x00` | tearing-effect (TE) line on |
| `0x36` | see above | order |
| `3a` | `0x55` | RGB565 |

## Set-up

After the chip's side is set up ([soc/display.md](../soc/display.md#set-up)):

1. **Reset line**, which is not a pin of the banks. Each level is several writes, in this order:
   - **high**, three writes: set bits 1:0 of `PWR_CON1` (`0x886c`); then clear bit 8 of `PWR_CON3` (`0x8874`); then `PWR_CON1` = (v & ~`0x38000400`) | `0x10000400`, v being the register's value read just before this write, so with bits 1:0 set: bit 10 is the line, and field 29:27 = 2 goes with it (F: the value the cameras as sold write there, probably the line's level, I; other values not tried);
   - **low**, two writes: clear bit 10 of `PWR_CON1`; then set bit 8 of `PWR_CON3`.

   High for 50 ms, low for 100 ms, high for 50 ms (M). Shorter does too, on a panel that was on before (M; right after power-on not tried): low 5 ms, high 120, then 5 after `0x11` and none after
   `0x29`, as the datasheet asks (8.5.1, 8.12, 7.1.11); or low 10 ms, high 50, then 20 after `0x11`.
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

The refresh is the panel's own clock's, which is not exact: the same setting has given periods of 624 and of 660 to 663 ticks, 52.5 and 49.5 Hz (M). Measure the period in each program; do not count on it.

**It can be set** (M): command `b1`, three bytes: extra clocks in a line, extra lines in a refresh, divider of the clock. It counts only between `fd 06 08` and `fd fa fc`, which open and close the maker's settings (G M); without them it changes nothing. With `0f 02` and the divider:

| Third byte | Period, in 1/32768 s | Rate | Picture |
|---|---|---|---|
| `04`, as in the table above | 662 | 49.5 Hz | right |
| `03` | 596 | 55.0 Hz | right |
| `02` | 530 | 61.8 Hz | right |
| `01` | 464 | 70.6 Hz | right |
| `00` | 397 | **82.5 Hz** | right |
| `05` | 331 | 99 Hz | **wrong**: ghosts and washed-out colours, even slowed to 83.5 Hz by extra clocks (`3f 02 05`); with `00 00 05`, 105 Hz, only the first line of the panel shows |
| `06`, `07` | 663, 331 | as `04`, `05` | not looked at |

These are not the steps of the datasheet's formula. **The TE line says nothing of the picture**: it comes at 105 Hz too, with nothing right on the screen. Command `b5`, the blanking around the picture, was not tried.

So a full frame fits in each refresh, with some 7 ms to spare; at 82.5 Hz only just.

## A picture from start to end

A landscape picture of 320 x 240 as one reads it, the simple way (`0x36` = `a0`). The picture is NV21 in the PSRAM: 320 x 240 bytes of brightness at an address L, 320 x 120 bytes of colour at an address C (V, U, V, U…; all `0x80` is
grey), both multiples of 32, written back from the data cache if it is on. Each step is M or F on its own page. **The sequence as a whole, written from these pages alone, was run in an emulator only**: it gave the
picture, upright and whole, and a black screen without step 7. [The program below](#the-program) does all of it and can be built as it stands.

1. The chip's side: steps 1 to 7 of [soc/display.md, "Set-up"](../soc/display.md#set-up).
2. The reset line: high 50 ms, low 100 ms, high 50 ms ([Set-up](#set-up) below, step 1).
3. The table of commands of [Set-up](#set-up), with **`0x36` = `a0`** in place of `36 00`, the waits after `0x11` and `0x29` included. PE2 low for each command byte, high for its data bytes, about 200 `l.nop` after each change.
4. Where the picture goes, then "write memory", **and no command after it**: `2a` with `00 00 01 3f` (columns 0 to 319), `2b` with `00 00 00 ef` (lines 0 to 239), `2c`.
5. PE2 high: set bit 2 of `GPIOE` (`0x8010`); about 200 `l.nop`. It stays high until the frame is sent.
6. The frame, steps 3 to 10 of [soc/display.md, "From picture to panel"](../soc/display.md#from-picture-to-panel) with w = 320 and h = 240. Written out, in this order:

| Register | Value |
|---|---|
| `LCD_CON` (`0xa800`), `COMP_CON` (`0xc800`) | 0 |
| `LCD_PND` (`0xa804`) | `00809f00` |
| `COMP_STA` (`0xc80c`) | 0 |
| `COMP_OSIZE` (`0xc810`), `COMP_SIZE` (`0xc820`) | `00ef013f`: (240 − 1) << 16, 320 − 1 |
| `COMP_YADR` (`0xc828`), `COMP_UVADR` (`0xc830`) | L, C |
| `COMP_YSTRIDE` (`0xc82c`), `COMP_UVSTRIDE` (`0xc834`) | 80 (decimal): 320 bytes a line / 4 |
| `COMP_XSCALE` (`0xc920`), `COMP_YSCALE` (`0xc924`) | `0x10000` |
| `COMP_SCAISIZE` (`0xc928`), `COMP_SCAOSIZE` (`0xc92c`) | `00ef013f` |
| `COMP_PARTS` (`0xc818`) | `0x52081` |
| `LCD_WIDTH` (`0xa840`), `LCD_HEIGHT` (`0xa844`), `LCD_WIDTHM1` (`0xa848`), `LCD_HEIGHTM1` (`0xa84c`) | 320, 240, 319, 239 (decimal) |
| `LCD_LEN` (`0xa854`) | `257ff`: 2 x 320 x 240 − 1 |
| `LCD_PACK` (`0xa85c`) | `0x02100008` |
| `LCD_68` (`0xa868`), `LCD_6C` (`0xa86c`) | 0 |
| `LCD_CON`, then `COMP_CON`, then `LCD_CON` | `0x11`, 3, `0x13`: it goes |
| wait | until bits 31 and 3 of `LCD_PND` and bit 0 of `COMP_STA` are all 1 |
| `COMP_STA`, then `LCD_PND` | 0, `0x00800800` |

7. The backlight: [below](#backlight).

**What a program started over USB finds already done**, on a camera that ran the firmware it is sold with before the loader took over:

| Step | Found | Known |
|---|---|---|
| 1, the chip's side | done: the screen's clock gates open, its pins routed, the controller set up | M: the controller's registers read so in the loader |
| 2, the reset line | not held low; the panel was reset once, when the camera was switched on | M for the line; F |
| 3, the commands | sent, with **`36 00`**, the panel's own order, not `a0`: the panel is awake (`0x11`), on (`0x29`), with 16-bit pixels, inverted colours and its TE pulses | F I: these are the last commands the cameras as sold send, and nothing in their code sends the panel another or pulls its reset line afterwards. The panel answers no read, so this was not measured |
| 7, the backlight | **off**: register `0x54` of the PMIC read `0x21`, bit 6 clear | M, six readings in the loader |

**Do all seven steps all the same.** Started from the flash or a card, a program finds none of them done; an emulator may start a program either way; and a program that leaves out the reset and the commands shows its
picture only for as long as the firmware before it left the panel that way, turned if it counted on `a0`. The screen is dark at the start in every case.

For the next picture: steps 4 to 6 again. The waits of steps 2 and 3 add up to 410 ms: feed the watchdog on the way. The same picture in the panel's own order, free of tearing, with `0x36` = `0x00`:
[soc/display.md, "A landscape picture in the panel's order"](../soc/display.md#a-landscape-picture-in-the-panels-order), which changes steps 3, 4 and 6 only (also run in the emulator: the same picture).

### The program

All of the above as one program in assembler, to build, see working and then change. It is entered as a program loaded over USB is ([soc/programs.md](../soc/programs.md#1-over-usb-by-the-bootroms-loader)): at 96 MHz, with the
PSRAM running, and takes the clock to 144 MHz first. It draws its picture itself and ends in a loop that feeds the watchdog.

**What shows**: eight upright bars of equal width, from left to right **white, yellow, cyan, green, magenta, red, blue, black**, and a small **black square in the top left corner**, on the white bar. The square at
the top right or at the bottom, or the bars lying down: the order (`0x36`) or the window (`2a`, `2b`) is wrong. Colours swapped (blue for red): V and U are swapped. Only grey bars: the colour plane or `COMP_1C` (`0xc81c`).

```
# A picture on the screen of the camera 211646: eight colour bars and a black square at the top left.
# For a start over USB with the PSRAM running; it takes the CPU's clock to 144 MHz. Code at 0x02000000, bytes at 0x02008000,
# picture at 0x02100000 (brightness) and 0x02200000 (colour). Uses r3 to r8 freely, r9 for calls.
    .nodelay
    .include "jt5295.inc"                   # the names of the registers and of their fields
    .equ LUMA,   0x02100000
    .equ CHROMA, 0x02200000

    .macro li reg, value                    # a 32-bit constant
    l.movhi \reg, ((\value) >> 16) & 0xffff
    l.ori   \reg, \reg, (\value) & 0xffff
    .endm
    .macro la reg, label                    # the address of a label
    l.movhi \reg, hi(\label)
    l.ori   \reg, \reg, lo(\label)
    .endm
    .macro wr number, value                 # register = value
    li      r3, \value
    l.mtspr r0, r3, \number
    .endm
    .macro setb number, mask                # set bits of a register
    l.mfspr r3, r0, \number
    li      r4, \mask
    l.or    r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro clrb number, mask                # clear bits of a register
    l.mfspr r3, r0, \number
    li      r4, ~(\mask)
    l.and   r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro zero first, last                 # registers first, first + 4, ... last = 0
    li      r5, \first
    li      r4, \last                      # in a register: the 16 bits of l.sfleui are sign-extended
1:  l.mtspr r5, r0, 0
    l.addi  r5, r5, 4
    l.sfleu r5, r4
    l.bf    1b
    .endm
    .macro wait ms
    l.addi  r3, r0, \ms
    l.jal   delay
    .endm

    .section .text
    .global _start
_start:
# soc/overview.md, "What a program needs": r0, stack, interrupts off, watchdog
    l.movhi r0, 0
    l.movhi r1, 0x0240                      # stack: the top of the PSRAM
    clrb    CPU_SR, CPU_SR_IE50 | CPU_SR_IE80
    wr      WDT_CON, WDT_CON_FEED | 5
# camera/board.md, "What must not be done": PA9 low, an output, before any other pin
    clrb    GPIOA, 0x200                    # soc/gpio.md, "A pin of the program's": the level first
    setb    GPIOA_USE, 0x200
    clrb    GPIOA_FEN, 0x200
    clrb    GPIOA_140, 0x200
    clrb    GPIOA_DIR, 0x200                # output
    clrb    GPIOA_FORCEH, 0x200
    clrb    GPIOA_FORCEL, 0x200
# THE CPU'S CLOCK TO 144 MHz (soc/clocks-power.md, "PLL1"). The program is entered at 96 MHz; from here on 144 MHz.
# The instruction cache emptied and on, USB let go, timer 0 running, then the switch
    clrb    ICACHE_CON, ICACHE_CON_EN
    wr      ICACHE_INV, 0
    setb    ICACHE_CON, ICACHE_CON_EN
    clrb    USB0_POWER, USB0_POWER_SOFTCONN
    wr      TMR0_CON, 0x721
    wr      TMR0_PR, 0x3fff
    li      r5, PLL1_RATE_F144M
    l.addi  r6, r0, PLL1_CON_F144M
    l.jal   set_clock

# The picture, NV21 (soc/display.md, "From picture to panel"): 320 x 240 bytes of brightness, then for
# each 2 x 2 pixels a byte V and a byte U. Eight bars of 40 pixels, their Y, V, U in the table `bars`.
    li      r5, LUMA
    l.addi  r6, r0, 240                     # lines
luma_line:
    la      r7, bars
luma_bar:
    l.lbz   r3, 0(r7)                       # Y of this bar
    l.addi  r8, r0, 40
luma_pixel:
    l.sb    0(r5), r3
    l.addi  r5, r5, 1
    l.addi  r8, r8, -1
    l.sfnei r8, 0
    l.bf    luma_pixel
    l.addi  r7, r7, 3
    l.lbz   r3, 0(r7)
    l.sfnei r3, 0                           # Y = 0 ends the table
    l.bf    luma_bar
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    luma_line

    li      r5, CHROMA
    l.addi  r6, r0, 120                     # lines of colour
chroma_line:
    la      r7, bars
chroma_bar:
    l.lbz   r3, 1(r7)                       # V
    l.lbz   r4, 2(r7)                       # U
    l.addi  r8, r0, 20
chroma_pair:
    l.sb    0(r5), r3
    l.sb    1(r5), r4
    l.addi  r5, r5, 2
    l.addi  r8, r8, -1
    l.sfnei r8, 0
    l.bf    chroma_pair
    l.addi  r7, r7, 3
    l.lbz   r3, 0(r7)
    l.sfnei r3, 0
    l.bf    chroma_bar
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    chroma_line

    li      r5, LUMA                        # the mark: 20 x 20 black at the top left, on the white bar
    l.addi  r6, r0, 20
mark_line:
    l.addi  r8, r0, 0
mark_pixel:
    l.add   r4, r5, r8
    l.addi  r3, r0, 16
    l.sb    0(r4), r3
    l.addi  r8, r8, 1
    l.sfnei r8, 20
    l.bf    mark_pixel
    l.addi  r5, r5, 320
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    mark_line
# The data cache is off when a program is entered. With it on, write the two planes back here.

# soc/display.md, "Set-up", steps 1 to 7: the chip's side
    clrb    CLK_GAT0, CLK_GAT0_COMP | CLK_GAT0_LCD # 1: clock gates 25 and 7
    clrb    PMUX_CON2, PMUX_CON2_LCD        # 2: pin mux, bits 9:6 = 13
    setb    PMUX_CON2, 13 << 6
    setb    GPIOC_USE, 0x1fe0                #    PC5-PC12: in use, outputs, the peripheral's
    clrb    GPIOC_DIR, 0x1fe0
    setb    GPIOC_FEN, 0x1fe0
    setb    GPIOE_USE, 0x1e                  #    PE1-PE4: in use; PE1, PE2, PE4 outputs, PE3 an input
    clrb    GPIOE_DIR, 0x16
    setb    GPIOE_DIR, 0x08
    setb    GPIOE_FEN, 0x1e
    wr      LCD_PND, 0x00809f00             # 3
    wr      LCD_PULSE, 6
    wr      LCD_0C, 0x44
    wr      LCD_10, 0x090000ff
    wr      CLK_LCDDIV, 0x28
    zero    LCD_14, LCD_38                  # 4
    wr      LCD_60, 0
    wr      LCD_64, 0
    wr      COMP_04, 0xf                    # 5
    wr      COMP_08, 0
    wr      COMP_STA, 0
    wr      COMP_BG, 0
    wr      COMP_1C, 0x707
    wr      COMP_POS, 0
    wr      COMP_ADJ, 0x4000
    zero    COMP_OV0SIZE, COMP_MAT3
    li      r5, COMP_COEF0                  # 6: the 40 filter words
    li      r4, COMP_COEF39
    la      r6, filter
filter_word:
    l.lwz   r3, 0(r6)
    l.mtspr r5, r3, 0
    l.addi  r6, r6, 4
    l.addi  r5, r5, 4
    l.sfleu r5, r4
    l.bf    filter_word
    wr      LCD_CON, LCD_CON_EN | LCD_CON_USE # 7

# camera/screen.md, "Set-up", step 1: the reset line, high 50 ms, low 100 ms, high 50 ms
    l.jal   reset_high
    wait    50
    clrb    PWR_CON1, PWR_CON1_OUT2EN       # low
    setb    PWR_CON3, PWR_CON3_LCDRST
    wait    100
    l.jal   reset_high
    wait    50

# camera/screen.md, "Set-up", step 2 and "A picture from start to end", steps 3 and 4: the commands,
# from the table `panel`: number of data bytes, 10 ms to wait afterwards, command, data. ff ends it.
    la      r7, panel
command:
    l.lbz   r6, 0(r7)                       # data bytes
    l.sfeqi r6, 0xff
    l.bf    commands_done
    l.lbz   r3, 2(r7)
    l.jal   panel_command
    l.addi  r8, r7, 3
data:
    l.sfeqi r6, 0
    l.bf    data_done
    l.lbz   r3, 0(r8)
    l.jal   panel_data
    l.addi  r8, r8, 1
    l.addi  r6, r6, -1
    l.j     data
data_done:
    l.lbz   r3, 1(r7)                       # the wait, in 10 ms
    l.muli  r3, r3, 10
    l.jal   delay
    l.or    r7, r8, r0
    l.j     command
commands_done:
# "write memory" (2c) was the last command. PE2 high, and it stays high (soc/display.md, "From picture to panel", step 2)
    l.jal   pe2_high

# soc/display.md, "From picture to panel", steps 3 to 10: the frame, 320 x 240 as it is in memory
    wr      LCD_CON, 0                      # 3
    wr      COMP_CON, 0
    wr      LCD_PND, 0x00809f00
    wr      COMP_STA, 0
    wr      COMP_OSIZE, 0x00ef013f          # 4: (240 - 1) << 16, 320 - 1
    wr      COMP_SIZE, 0x00ef013f
    wr      COMP_YADR, LUMA
    wr      COMP_UVADR, CHROMA
    wr      COMP_YSTRIDE, 80                #    320 bytes a line / 4
    wr      COMP_UVSTRIDE, 80
    wr      COMP_XSCALE, 0x10000            # 5: scaler, 1 to 1
    wr      COMP_YSCALE, 0x10000
    wr      COMP_SCAISIZE, 0x00ef013f
    wr      COMP_SCAOSIZE, 0x00ef013f
    wr      COMP_PARTS, COMP_PARTS_PLAIN    # 6
    wr      LCD_WIDTH, 320                  # 7
    wr      LCD_HEIGHT, 240
    wr      LCD_WIDTHM1, 319
    wr      LCD_HEIGHTM1, 239
    wr      LCD_LEN, 2 * 320 * 240 - 1
    wr      LCD_PACK, LCD_PACK_RGB565
    wr      LCD_68, 0
    wr      LCD_6C, 0
    wr      LCD_CON, LCD_CON_EN | LCD_CON_USE # 8: it goes
    wr      COMP_CON, COMP_CON_EN | COMP_CON_START
    wr      LCD_CON, LCD_CON_EN | LCD_CON_SEND | LCD_CON_USE
    li      r4, 0x80000008                  # 9: bits 31 and 3 of LCD_PND, then bit 0 of COMP_STA
frame_sent:
    l.mfspr r3, r0, LCD_PND
    l.and   r3, r3, r4
    l.sfne  r3, r4
    l.bf    frame_sent
frame_made:
    l.mfspr r3, r0, COMP_STA
    l.andi  r3, r3, COMP_STA_DONE
    l.sfeqi r3, 0
    l.bf    frame_made
    wr      COMP_STA, 0                     # 10
    wr      LCD_PND, LCD_PND_CLRFRAME | LCD_PND_B23

# camera/screen.md, "Backlight", by camera/power.md, "The bus": bit 6 of the PMIC's register 0x54
    clrb    CLK_GAT0, CLK_GAT0_PMIC         # the bus's clock gate, bit 17
    setb    PMIC_CON, PMIC_CON_EN
    setb    PMIC_CON, PMIC_CON_EN | PMIC_CON_SEL # selected
    l.addi  r3, r0, 0x54                    # read register 0x54
    l.jal   pmic_byte
    l.addi  r3, r0, 0
    l.jal   pmic_byte
    l.ori   r6, r3, 0x40                    # what was read, with bit 6
    clrb    PMIC_CON, PMIC_CON_SEL          # done
    setb    PMIC_CON, PMIC_CON_EN | PMIC_CON_SEL
    l.addi  r3, r0, 0x55                    # write register 0x54
    l.jal   pmic_byte
    l.or    r3, r6, r0
    l.jal   pmic_byte
    clrb    PMIC_CON, PMIC_CON_SEL

forever:                                    # the panel keeps the picture; the watchdog goes on
    wait    500
    l.j     forever

# r3 milliseconds at 144 MHz: 24000 turns of 6 cycles each. Feeds the watchdog every millisecond.
delay:
    l.sfeqi r3, 0
    l.bf    delay_done
    l.movhi r4, 0x0005
    l.ori   r4, r4, 0x0005
    l.mtspr r0, r4, WDT_CON
    l.addi  r4, r0, 24000
delay_turn:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    delay_turn
    l.addi  r3, r3, -1
    l.j     delay
delay_done:
    l.jr    r9

    .balignl 32, 0x15000000                 # l.nop: the next seven instructions in one block of 32 bytes
set_clock:
    l.mtspr r0, r5, PLL1_RATE
    l.mtspr r0, r6, PLL1_CON
    l.addi  r4, r0, 500                     # the PSRAM does not answer meanwhile
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9

# camera/screen.md, "Set-up", step 1: the reset line high, three writes
reset_high:
    setb    PWR_CON1, 3
    clrb    PWR_CON3, PWR_CON3_LCDRST
    clrb    PWR_CON1, 0x38000400
    setb    PWR_CON1, 0x10000400
    l.jr    r9

# soc/display.md, "Single bytes": the byte in r3 to the panel, as a command (PE2 low) or as data (PE2 high)
panel_command:
    l.mfspr r4, r0, GPIOE
    l.addi  r5, r0, -5                      # the mask fffffffb
    l.and   r4, r4, r5
    l.j     panel_byte
panel_data:
    l.mfspr r4, r0, GPIOE
    l.ori   r4, r4, 4
panel_byte:
    l.mtspr r0, r4, GPIOE
    l.addi  r4, r0, 200                     # let PE2 settle: 200 l.nop
1:  l.nop
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.mtspr r0, r3, LCD_DATA
2:  l.mfspr r4, r0, LCD_PND                 # wait for bit 31
    l.sfgesi r4, 0
    l.bf    2b
    l.jr    r9
pe2_high:
    l.mfspr r4, r0, GPIOE
    l.ori   r4, r4, 4
    l.mtspr r0, r4, GPIOE
    l.addi  r4, r0, 200
1:  l.nop
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9

# camera/power.md, "The bus", step 2: sends r3, gives the answer in r3
pmic_byte:
    l.mtspr r0, r3, PMIC_DATA
1:  l.mfspr r3, r0, PMIC_CON                # until bit 3 is 0
    l.andi  r3, r3, PMIC_CON_BUSY
    l.sfnei r3, 0
    l.bf    1b
    l.mfspr r3, r0, PMIC_DATA
    l.jr    r9

# soc/display.md, "Set-up": the 40 filter words. Words may stand in .text: they are turned round with it.
filter:
    .rept 8
    .word 0x40000000, 0x00000000
    .endr
    .word 0x00004000, 0xff083efb, 0xfc123af8, 0xfa1e31f7, 0xf82729f8, 0xf7311efa, 0xf83a12fc, 0xfb3e08ff
    .rept 8
    .word 0x40000000, 0x00000000
    .endr

    .section .bytes, "a"                    # bytes as they are
bars:                                       # Y, V, U
    .byte 235, 128, 128                     # white
    .byte 210, 146,  16                     # yellow
    .byte 170,  16, 166                     # cyan
    .byte 145,  34,  54                     # green
    .byte 106, 222, 202                     # magenta
    .byte  81, 240,  90                     # red
    .byte  41, 110, 240                     # blue
    .byte  16, 128, 128                     # black
    .byte 0
panel:                                      # camera/screen.md, "Set-up": the maker's settings
    .byte 2, 0, 0xfd, 0x06, 0x08
    .byte 2, 0, 0x61, 0x07, 0x04
    .byte 3, 0, 0x62, 0x00, 0x04, 0x40
    .byte 3, 0, 0x65, 0x08, 0x10, 0x21
    .byte 3, 0, 0x66, 0x08, 0x10, 0x21
    .byte 2, 0, 0x67, 0x21, 0x40
    .byte 4, 0, 0x68, 0x9f, 0x30, 0x2a, 0x21
    .byte 3, 0, 0xb1, 0x0f, 0x02, 0x04
    .byte 1, 0, 0xb4, 0x01
    .byte 4, 0, 0xb5, 0x02, 0x02, 0x0a, 0x14
    .byte 5, 0, 0xb6, 0x44, 0x00, 0x9f, 0x00, 0x02
    .byte 2, 0, 0xe6, 0x00, 0xff
    .byte 6, 0, 0xe7, 0x01, 0x04, 0x03, 0x03, 0x00, 0x12
    .byte 3, 0, 0xe8, 0x00, 0x50, 0x00
    .byte 1, 0, 0xec, 0x52
    .byte 1, 0, 0xdf, 0x11
    .byte 8, 0, 0xe0, 0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0f, 0x16
    .byte 8, 0, 0xe3, 0x16, 0x10, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05
    .byte 2, 0, 0xe1, 0x2f, 0x76
    .byte 2, 0, 0xe4, 0x75, 0x2f
    .byte 6, 0, 0xe2, 0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f
    .byte 6, 0, 0xe5, 0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26
    .byte 2, 0, 0xf6, 0x01, 0x30
    .byte 3, 0, 0xf1, 0x01, 0x01, 0x02
    .byte 2, 0, 0xfd, 0xfa, 0xfc
    .byte 1, 0, 0x3a, 0x55                  # RGB565
    .byte 1, 0, 0x35, 0x00                  # TE line on
    .byte 1, 0, 0x36, 0xa0                  # landscape, as one reads
    .byte 0, 20, 0x11                       # out of sleep, then 200 ms
    .byte 0, 0, 0x20                        # not inverted
    .byte 0, 1, 0x29                        # on, then 10 ms
    .byte 4, 0, 0x2a, 0x00, 0x00, 0x01, 0x3f    # columns 0 to 319
    .byte 4, 0, 0x2b, 0x00, 0x00, 0x00, 0xef    # lines 0 to 239
    .byte 0, 0, 0x2c                        # write memory: the last command
    .byte 0xff
```

Built as [soc/programs.md](../soc/programs.md#building-code-for-this-cpu) says, the code to `0x02000000`, the bytes to `0x02008000`, entry `0x02000000`:

```
or1k-elf-as -I . -o picture.o picture.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.bytes=0x02008000 -o picture.elf picture.o
or1k-elf-objcopy -O binary -j .text  --reverse-bytes=4 picture.elf code.bin     # 2176 bytes, to 0x02000000
or1k-elf-objcopy -O binary -j .bytes                   picture.elf bytes.bin    # 223 bytes, to 0x02008000
```

**What was verified, and what was not.** Built with these commands (binutils 2.42) and run in an emulator of this camera, started as the loader starts a program, from the two files and also packed as
[a program file](../soc/programs.md#a-file-for-a-program): the clock went to 144 MHz, the picture described above came, 0.43 s after the entry, the reset line was high 50 ms, low 100 ms and high again as the emulator counts time, and its log had no complaint. Its panel was reset by the program's reset line, and stayed black when the command `0x11` was left out of the table.
**Run on the camera**, with its last loop ended after 3 s: the eight bars in their order and the black
square at the top left. What a camera needs and the emulator does not check:

- **The waits.** The emulator's panel takes commands at once. The delay loop counts 24000 turns of 6 cycles for a millisecond ([soc/cpu.md](../soc/cpu.md#timing)), which is right at 144 MHz only (16000 at 96 MHz), and was not compared with a clock.
- **The maker's settings** (the commands from `fd` to the second `fd`): the emulator's panel shows the same picture without them.
- **The PSRAM.** The program and its picture lie in it. On a camera whose flash holds nothing it is not running: [soc/programs.md](../soc/programs.md#1-over-usb-by-the-bootroms-loader).
- **The change of clock.** The emulator takes it at once, with the PSRAM answering all the while: it does not tell whether the seven instructions of `set_clock` lie in one block of 32 bytes
  ([soc/clocks-power.md](../soc/clocks-power.md#pll1-the-cpus-clock)), nor what USB makes of it.
- **The caches.** The program empties the instruction cache and turns it on, for the change of clock, and leaves the data cache as it finds it: off, by what is known of a program's entry
  ([soc/boot.md](../soc/boot.md#state-when-a-program-starts)). Entered with the data cache on, it must write the two planes back before the frame.
- **The supplies.** Started first after power-on, a program must also keep the camera on ([power.md](power.md#turning-on)); this one does not.

## Backlight

Bit 6 of register `0x54` of the [PMIC](power.md#registers), which is reached by [a bus of its own](power.md#the-bus): read the register, set bit 6 (`0x40`) in what was read, write it back. **These are two commands, each with its own select and deselect**
(the three steps of ["The bus"](power.md#the-bus), twice):

1. Set `0x140` in `PMIC_CON` (`0x88e0`). Send `0x54`, then send 0: the answer to the second byte is the register's value. Clear bit 8 of `PMIC_CON`.
2. Set `0x140` in `PMIC_CON` again. Send `0x55`, then the value with bit 6 set. Clear bit 8 of `PMIC_CON`.

These two commands are what works (M). The only thing not known (?) is a shortcut that nobody needs: all four bytes within one selection, which was never tried on a camera, where every exchange seen to work had one command to a selection. **Until bit 6 is set the screen is dark**, whatever was sent to the panel (M). Turn it off for real rest: the panel's own sleep was not tried.

**Dimming.** The bit is on or off, and no register for a level is known. Switching it in turn, by the program, dims the light only when it stays off long enough, because **the light goes on shining for about 10 ms after the bit is cleared** (M, at 50 Hz). A command to the bus takes about 8 µs (M).

At 50 Hz, periods of 20 ms (M: the share of time lit, from a film at 120 pictures a second):

| Bit set, share of the time | Light, of steady |
|---|---|
| 100 %, 75 % | all |
| 50 % | 97 % |
| 35 % | 83 % |
| 25 % | 71 % |
| 15 % | 62 % |
| 10 % | 61 % |
| 5 % | 57 % |
| 2 % | 54 % |

**About half the light is the least that 50 Hz gives**, and the eye saw no flicker. At 100 Hz and above nothing changes (M); 1 Hz blinks (M). A slower rate would go lower (about 40 % at 40 Hz, I), and may flicker: not judged. What it saves was not measured.

## Reading back

Not possible with the pins that are known. The controller has a read line, and commands that answer: its identity `0x04`, its state `0x09`, the line being refreshed
`0x45` (G). None of the screen's known pins is that line, and after such a command nothing drives the data lines (M). Where the
read line goes is not known. No command to read the picture memory back is in the datasheet's list. The panel's touch or brightness sensors: none known.

**Sources.** [Dimming the backlight](../../../re/backlight.md); [the screen's pins and the attempt to read back](../../../re/screen-pins.md); [frame times](../../../re/interrupts.md); [the panel's record in the flash of the cameras as sold](../../../re/stock-flash.md).
