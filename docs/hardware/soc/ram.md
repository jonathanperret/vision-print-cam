# The PSRAM

The camera's main RAM: 4 MiB at `0x02000000`–`0x023fffff`, a chip of its own behind a controller at registers `0xf800`–`0xf8ac`. **After a reset it does not answer**: something has to start it, and
until then a program has only the 20 KiB of [on-chip RAM](memory-map.md#on-chip-ram). The BootROM does not do it: its routine for a RAM chip (`0x103d94`, registers `0x98c0`…) is for
another kind of chip, which this camera does not have.

So the first code to run after a reset, from the flash, from a card, or over USB on a camera whose flash holds nothing, must do what is below **before anything is loaded to
`0x02000000`**, running from on-chip RAM. How to get such code run before the rest is loaded: [boot.md](boot.md#code-before-the-load).

**Its type** is inferred (I): the start-up of the cameras as sold names it `PSRM` in its text (F), and the maker's code that it expects from the chip, step 5 [below](#the-controller), is one that
PSRAM chips (pseudo-static RAM) give (G). Nobody has read the part.

**How it is known.** F throughout: these are the writes, with their values and in their order, of the code that starts the chip in the cameras as they are sold; every camera runs
them at each start. They were not tried as a routine written anew, nor in another order, and what most of the values mean is not known. The USB loader runs from the ROM and the on-chip RAM, so it
does not need the chip: a start that goes wrong can be tried again from there.

## Before it: clocks

The chip is started with the CPU on PLL1 at 144 MHz and PLL2 set. In this order, from on-chip RAM:

| Step | Write | |
|---|---|---|
| 1 | `PWR_CON0` (`0x8868`): bits 14:13 = 2; wait 20 turns | "turn": one turn of a waiting loop of five instructions; the CPU's clock at this point is not known |
| 2 | `PWR_CON0`: bits 27:23 = 8; then set bit 22; wait 500 turns | meaning unknown |
| 3 | `WDT_CON` (`0x880c`) = `0x5500` | the watchdog, stopped: the waits below are long |
| 4 | set bit 24 of `CLK_CON0` (`0x8848`); `TMR0_CON` (`0x9800`) = `0x700`, `TMR0_PR` (`0x9808`) = `3fff`, `TMR0_CNT` (`0x9804`) = 0, set bit 0 of `TMR0_CON` | timer 0 counts the 32768 Hz oscillator; wait until `TMR0_CNT` is above 16 to know that it runs |
| 5 | `PLL1_RATE` (`0x885c`) = `112a8800`, `PLL1_CON` (`0x8858`) = `0x1123` | PLL1, 144 MHz |
| 6 | `PLL2_RATE` (`0x8864`) = `0bebc200`, `PLL2_CON` (`0x8860`) = `0x1623` | PLL2 |
| 7 | low byte of `CLK_CON1` (`0x884c`) = 1; set bits 1:0 of `CLK_CON0`; wait 500 turns | the CPU is on PLL1 from here (I) |

If the oscillator of step 4 does not run, that code takes another way (an oscillator in the PMIC, other PLL values); it is not described here, and this camera is not known to
take it.

A turn of the waiting loop takes about 8 cycles, 56 ns at 144 MHz (I, by [the timing of instructions](cpu.md#timing)); the numbers of turns are the code's.

## The pins

`GPIO_288` (`0x8288`) and `GPIO_280` (`0x8280`), which are no bank's registers, bit by bit, for i from 0 to 12: set bit 14 + i of `GPIO_288`, bit i of `GPIO_288`, bit 14 + i of `GPIO_280`. At the end `GPIO_288` has
`07ffdfff` set and `GPIO_280` `07ffc000`. Probably the lines to the chip (I).

## The controller

| Step | Write |
|---|---|
| 1 | clear bit 0 of `RST_CON1` (`0x8884`); wait 100 turns; set it; wait 1000 turns: the controller's reset (I) |
| 2 | read `PSRAM_CAL` (`0xf818`). While any of its bits 15, 23, 31 is set: add 1 to the field of three bits below each one that is set (10:8, 18:16, 26:24) and write it back, the rest unchanged. When none is set, wait 10000 turns and look again; go on when none is set then either |
| 3 | the table below, in its order |
| 4 | wait until `PSRAM_STA` (`0xf860`) reads 3 |
| 5 | read `PSRAM_ID0` (`0xf840`), `PSRAM_ID1` (`0xf844`), `PSRAM_ID2` (`0xf848`): what the chip says of itself. A chip of 4 MiB gives `0d` in bits 4:0 of `PSRAM_ID1` and 1 in bits 4:3 of `PSRAM_ID2` (8 MiB: 2 there) |
| 6 | clear bits 14:13 of `PSRAM_AC` (`0xf8ac`) |

| Register | Value | | Register | Value |
|---|---|---|---|---|
| `PSRAM_04` (`0xf804`) | `0x80000001` | | `PSRAM_58` (`0xf858`) | `0008000b` |
| `PSRAM_28` (`0xf828`) | `0140752b` | | `PSRAM_5C` (`0xf85c`) | `0103000c` |
| `PSRAM_2C` (`0xf82c`) | `0x00000191` | | `PSRAM_64` (`0xf864`) | `80030d40` |
| `PSRAM_30` (`0xf830`) | `0000024b` | | `PSRAM_3C` (`0xf83c`) | `0x00008019` |
| `PSRAM_34` (`0xf834`) | `00030d40` | | `PSRAM_10` (`0xf810`) | `000f0003` |
| `PSRAM_38` (`0xf838`) | `000186a0` | | `PSRAM_84` (`0xf884`) | `0000408a` |
| `PSRAM_68` (`0xf868`) | `0x00007536` | | `PSRAM_80` (`0xf880`) | `0x01070007` |
| `PSRAM_6C` (`0xf86c`) | `0x00000010` | | `PSRAM_A4` (`0xf8a4`) | `0x00000000` |
| `PSRAM_70` (`0xf870`) | `0x00007534` | | `PSRAM_90` (`0xf890`) | `000000c9` |
| `PSRAM_74` (`0xf874`) | `000186a6` | | `PSRAM_94` (`0xf894`) | `0x00000005` |
| `PSRAM_78` (`0xf878`) | `0x00000010` | | `PSRAM_START` (`0xf800`) | `0x00000001`, last: it starts |
| `PSRAM_7C` (`0xf87c`) | `0x00007534` | | | |

(Down the left column, then down the right one.) If step 5 does not give those answers the chip is not the one these values are for: do the controller's steps again from 1 with
another set. The one other set known that can be told to have worked is for 8 MiB; it is in the notes, since no camera is known to have that chip.

The RAM then holds anything at all. `PSRAM_TIM` (`0xf81c`) (two timing numbers, bits 8:1 and 18:11, with bits 0 and 10 set) and `PSRAM_TIMSTA` (`0xf898`) (the two numbers in force, 7:0 and 15:8) allow the timing
to be tried by hand, writing a pattern through the RAM and reading it back for each value; the start above does not need it.

## Example

All of the above, in its order. It takes as given r0 = 0 and the macros of [the start-up of the examples](programs.md#the-start-up-of-the-examples), but none of its code: this runs **from on-chip RAM**, in a chip just reset, as the first thing a program does.
It ends at `psram_runs` or at `psram_not_this_chip`.

```
    .macro  turns n                         # a wait of n turns of five instructions
    li      r4, \n
8:  l.addi  r4, r4, -1
    l.nop
    l.nop
    l.sfnei r4, 0
    l.bf    8b
    .endm
# "Before it: clocks"
    field   PWR_CON0, PWR_CON0_OUT3LVL, 2 << PWR_CON0_OUT3LVL_POS # 1
    turns   20
    field   PWR_CON0, 0x0f800000, 8 << 23   # 2
    setb    PWR_CON0, 0x00400000
    turns   500
    wr      WDT_CON, WDT_CON_STOP           # 3: the watchdog stopped
    setb    CLK_CON0, CLK_CON0_OSC32K       # 4: timer 0 on the 32768 Hz oscillator
    wr      TMR0_CON, TMR0_CON_CLKSEL_OSC32K
    wr      TMR0_PR, 0x3fff
    wr      TMR0_CNT, 0
    setb    TMR0_CON, TMR0_CON_EN
1:  l.mfspr r3, r0, TMR0_CNT                #    until it is above 16: the oscillator runs
    l.sfleui r3, 16
    l.bf    1b
    wr      PLL1_RATE, PLL1_RATE_F144M      # 5: PLL1, 144 MHz
    wr      PLL1_CON, PLL1_CON_F144M
    wr      PLL2_RATE, 0x0bebc200           # 6: PLL2
    wr      PLL2_CON, 0x1623
    field   CLK_CON1, CLK_CON1_SYSDIV, 1    # 7
    setb    CLK_CON0, CLK_CON0_CPUSEL
    turns   500
# "The pins": for i from 0 to 12
    l.addi  r5, r0, 0
2:  l.addi  r6, r0, 1
    l.sll   r6, r6, r5                      # bit i
    l.slli  r7, r6, 14                      # bit 14 + i
    l.mfspr r3, r0, GPIO_288
    l.or    r3, r3, r7
    l.mtspr r0, r3, GPIO_288
    l.or    r3, r3, r6
    l.mtspr r0, r3, GPIO_288
    l.mfspr r3, r0, GPIO_280
    l.or    r3, r3, r7
    l.mtspr r0, r3, GPIO_280
    l.addi  r5, r5, 1
    l.sfnei r5, 13
    l.bf    2b
# "The controller"
    clrb    RST_CON1, RST_CON1_PSRAM        # 1
    turns   100
    setb    RST_CON1, RST_CON1_PSRAM
    turns   1000
    l.addi  r7, r0, 0                       # 2: r7 = 1 once a look has found none of the three bits
3:  l.mfspr r5, r0, PSRAM_CAL
    li      r6, 0x80808000                  #    bits 31, 23, 15
    l.and   r6, r5, r6
    l.sfeqi r6, 0
    l.bf    4f
    l.srli  r6, r6, 7                       #    1 for the field below each bit that is set
    l.add   r5, r5, r6
    l.mtspr r0, r5, PSRAM_CAL
    l.addi  r7, r0, 0
    l.j     3b
4:  l.sfnei r7, 0
    l.bf    5f                              #    none again after the wait: go on
    l.addi  r7, r0, 1
    turns   10000
    l.j     3b
5:  la      r7, psram_table                 # 3: the table, in its order: 23 registers, f800 the last
    l.addi  r6, r0, 23
6:  l.lwz   r5, 0(r7)
    l.lwz   r3, 4(r7)
    l.mtspr r5, r3, 0
    l.addi  r7, r7, 8
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    6b
7:  l.mfspr r3, r0, PSRAM_STA               # 4: until it reads 3. Give this wait an end
    l.sfnei r3, 3
    l.bf    7b
    l.mfspr r3, r0, PSRAM_ID0               # 5: what the chip says of itself
    l.mfspr r3, r0, PSRAM_ID1
    l.andi  r3, r3, PSRAM_ID1_ID
    l.sfnei r3, 0x0d
    l.bf    psram_not_this_chip
    l.mfspr r3, r0, PSRAM_ID2
    l.andi  r3, r3, PSRAM_ID2_SIZE
    l.sfnei r3, 1 << 3
    l.bf    psram_not_this_chip
    clrb    PSRAM_AC, 0x6000                # 6
    l.j     psram_runs
psram_table:
    .word   PSRAM_04, 0x80000001,  PSRAM_28, 0x0140752b,  PSRAM_2C, 0x00000191,  PSRAM_30, 0x0000024b
    .word   PSRAM_34, 0x00030d40,  PSRAM_38, 0x000186a0,  PSRAM_68, 0x00007536,  PSRAM_6C, 0x00000010
    .word   PSRAM_70, 0x00007534,  PSRAM_74, 0x000186a6,  PSRAM_78, 0x00000010,  PSRAM_7C, 0x00007534
    .word   PSRAM_58, 0x0008000b,  PSRAM_5C, 0x0103000c,  PSRAM_64, 0x80030d40,  PSRAM_3C, 0x00008019
    .word   PSRAM_10, 0x000f0003,  PSRAM_84, 0x0000408a,  PSRAM_80, 0x01070007,  PSRAM_A4, 0x00000000
    .word   PSRAM_90, 0x000000c9,  PSRAM_94, 0x00000005,  PSRAM_START, 0x00000001
```

Run in an emulator of this camera only, as a program of 2 sectors that the BootROM loaded from a flash image to on-chip `0x1000` and entered in a chip just reset: it came to `psram_runs`, the emulator's PSRAM, which answers nothing before, then kept what
was stored in it, and the log had no complaint but that the program did not secure the supplies; of the table's registers it says that it only stores them. The emulator's chip gives the answers of step 5 and no bit of `PSRAM_CAL` (`0xf818`), and does not judge the values of the table or the waits.
**Not run on a camera**, and never tried there as a routine written anew ([above](#the-psram)).

## Afterwards

- **While the CPU's clock is changed the PSRAM does not answer**: the code that changes it, and its stack, must be in the cache or on chip
  ([clocks-power.md](clocks-power.md#pll1-the-cpus-clock)).
- Do not write these registers from code that runs in the PSRAM.
- A restart of the chip (watchdog, `0x39` to `WDT_CON` (`0x880c`), reset button) starts everything over: the PSRAM has to be started again, and what it held should not be relied on.
- Whether its contents last through a restart with the power kept, and for how long without, is not known. They are lost at power-off.

**Sources.** [The code these writes were read in, with its other sets of values](../../../re/bootstrap.md).
