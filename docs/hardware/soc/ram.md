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
| 1 | `0x8868`: bits 14:13 = 2; wait 20 turns | "turn": one turn of a waiting loop of five instructions; the CPU's clock at this point is not known |
| 2 | `0x8868`: bits 27:23 = 8; then set bit 22; wait 500 turns | meaning unknown |
| 3 | `0x880c` = `0x5500` | the watchdog, stopped: the waits below are long |
| 4 | set bit 24 of `0x8848`; `0x9800` = `0x700`, `0x9808` = `3fff`, `0x9804` = 0, set bit 0 of `0x9800` | timer 0 counts the 32768 Hz oscillator; wait until `0x9804` is above 16 to know that it runs |
| 5 | `0x885c` = `112a8800`, `0x8858` = `0x1123` | PLL1, 144 MHz |
| 6 | `0x8864` = `0bebc200`, `0x8860` = `0x1623` | PLL2 |
| 7 | low byte of `0x884c` = 1; set bits 1:0 of `0x8848`; wait 500 turns | the CPU is on PLL1 from here (I) |

If the oscillator of step 4 does not run, that code takes another way (an oscillator in the PMIC, other PLL values); it is not described here, and this camera is not known to
take it.

A turn of the waiting loop takes about 8 cycles, 56 ns at 144 MHz (I, by [the timing of instructions](cpu.md#timing)); the numbers of turns are the code's.

## The pins

`0x8288` and `0x8280`, which are no bank's registers, bit by bit, for i from 0 to 12: set bit 14 + i of `0x8288`, bit i of `0x8288`, bit 14 + i of `0x8280`. At the end `0x8288` has
`07ffdfff` set and `0x8280` `07ffc000`. Probably the lines to the chip (I).

## The controller

| Step | Write |
|---|---|
| 1 | clear bit 0 of `0x8884`; wait 100 turns; set it; wait 1000 turns: the controller's reset (I) |
| 2 | read `0xf818`. While any of its bits 15, 23, 31 is set: add 1 to the field of three bits below each one that is set (10:8, 18:16, 26:24) and write it back, the rest unchanged. When none is set, wait 10000 turns and look again; go on when none is set then either |
| 3 | the table below, in its order |
| 4 | wait until `0xf860` reads 3 |
| 5 | read `0xf840`, `0xf844`, `0xf848`: what the chip says of itself. A chip of 4 MiB gives `0d` in bits 4:0 of `0xf844` and 1 in bits 4:3 of `0xf848` (8 MiB: 2 there) |
| 6 | clear bits 14:13 of `0xf8ac` |

| Register | Value | | Register | Value |
|---|---|---|---|---|
| `f804` | `0x80000001` | | `f858` | `0008000b` |
| `f828` | `0140752b` | | `f85c` | `0103000c` |
| `f82c` | `0x00000191` | | `f864` | `80030d40` |
| `f830` | `0000024b` | | `f83c` | `0x00008019` |
| `f834` | `00030d40` | | `f810` | `000f0003` |
| `f838` | `000186a0` | | `f884` | `0000408a` |
| `f868` | `0x00007536` | | `f880` | `0x01070007` |
| `f86c` | `0x00000010` | | `f8a4` | `0x00000000` |
| `f870` | `0x00007534` | | `f890` | `000000c9` |
| `f874` | `000186a6` | | `f894` | `0x00000005` |
| `f878` | `0x00000010` | | `f800` | `0x00000001`, last: it starts |
| `f87c` | `0x00007534` | | | |

(Down the left column, then down the right one.) If step 5 does not give those answers the chip is not the one these values are for: do the controller's steps again from 1 with
another set. The one other set known that can be told to have worked is for 8 MiB; it is in the notes, since no camera is known to have that chip.

The RAM then holds anything at all. `0xf81c` (two timing numbers, bits 8:1 and 18:11, with bits 0 and 10 set) and `0xf898` (the two numbers in force, 7:0 and 15:8) allow the timing
to be tried by hand, writing a pattern through the RAM and reading it back for each value; the start above does not need it.

## Afterwards

- **While the CPU's clock is changed the PSRAM does not answer**: the code that changes it, and its stack, must be in the cache or on chip
  ([clocks-power.md](clocks-power.md#pll1-the-cpus-clock)).
- Do not write these registers from code that runs in the PSRAM.
- A restart of the chip (watchdog, `0x39` to `0x880c`, reset button) starts everything over: the PSRAM has to be started again, and what it held should not be relied on.
- Whether its contents last through a restart with the power kept, and for how long without, is not known. They are lost at power-off.

**Sources.** [The code these writes were read in, with its other sets of values](../../../re/bootstrap.md).
