# SD card controller

Runs on the camera with one data line, reading and writing (M).

**On this camera the other three data lines are on the motor's pins** (PA3, PE10, PE11): **one line only**, and never set bit 2 of `SD_CON` (`0x9880`). No pin says whether a card is in or whether its lock is set.

## Registers

`SD_CON` (`0x9880`), control and state:

| Bit | Written | Read |
|---|---|---|
| 0 | controller on | |
| 1 | 1: watch whether the card is busy (bit 20 then says ready). Set by the set-up's `0x42`, cleared before each receiving, set and cleared around the wait after a writing (F). It does not choose between sending and receiving: bit 5 of `SD_EVENT` (`0x9884`) does. Whether a transfer cares for it is [not known](#bit-1-of-0x9880-during-a-transfer) | |
| 2 | four data lines | |
| 3, 31 | high speed | |
| 6 | set at the set-up | |
| 11 | | error in the answer to the change of speed |
| 13:12 | cleared at the set-up | |
| 15 | | data transfer done |
| 16 | | data error (check sum) |
| 17 | | command done |
| 19 | | the card did not reply |
| 20 | | the card is ready (with bit 1 set) |
| 22:21 | | after a sector sent: 2 taken. No meaning after a reading |

`SD_EVENT` (`0x9884`), events: writing the low bits **sends the command**: 1 with a short reply, 2 without, 3 with a long one, 5 with a short one and a wait while the card is busy. **Bit 4 starts a transfer of data** by DMA; **bit 5, set with it,
makes it a sending**, to the card: `0x10` receives, `0x30` sends (F). Bits 15 and 17, written 1, acknowledge "data done" and "command done".
Clear only the one meant, by writing 0 for the other.

These are writes of the whole register: the BootROM writes the kind of reply, `0x20000`, `0x8000` and `0x10` to it as they stand ([bootrom.md](bootrom.md#card), F).

Which reply for which command (F): 2 for commands 0, 4 and 15; 3 for 2, 9 and 10; 5 for 7 and 12; 1 for all the others.

| Register | Meaning |
|---|---|
| `SD_BAUD` (`0x9888`) | divider, 8 bits: CPU clock / f − 1. At 144 MHz: 255 is 562 kHz, 239 600 kHz, 5 24 MHz, 2 48 MHz. At 96 MHz: 255 is 375 kHz, 239 400 kHz, 159 600 kHz, 3 24 MHz, 1 48 MHz (I for 96 MHz, by the formula) |
| `SD_REPLYADR` (`0x988c`) | address of long replies, in on-chip RAM: `0x2000` |
| `SD_DMAADR` (`0x9890`), `SD_DMALEN` (`0x9894`) | DMA address; bytes. 0 bytes at the end of a transfer |
| `SD_CMD` (`0x9898`) | command number + `0x40` |
| `SD_ARG` (`0x989c`) | argument; then the short reply |

## Set-up

Clear bit 22 of `CLK_GAT0` (`0x8840`); set bit 12 of `ARB_00` (`0x9280`), bit 16 of `PMUX_CON1` (`0x8344`); PA0–PA2: set in `GPIOA_FEN` (`0x8100`), pull-ups; PA2 output, PA1 input; `SD_CON` (`0x9880`) = 0, then `0x42`; `SD_BAUD` (`0x9888`) = the divider for identifying, for the clock the CPU runs at (table above: 255 or 239 at 144 MHz, 239 at 96 MHz); `SD_EVENT` (`0x9884`) = 0; bit 0 of `SD_CON`. PA2 as a low output works (M); the cameras as sold make it an output too and leave its level as it is (F).

**Then 10 ms before the first command**, with the clock running: the SD specification asks for 74 of
its
periods at least. Without that wait the card sometimes answered no command at all (bit 19 each
time),
and went on so when started again with the wait, until the camera had been restarted; with it, it
answered
in the same circumstances (M).

Then the card, as the SD specification has it (G, M): commands 0, 8 (`1aa`), 55 + 41 until bit 31 of the reply, 2, 3, 9, 7, 16 (512), and 6 for high speed; divider 255 or 239 until then, then 5 or 2 at 144 MHz.

**The argument of command 41** (F, M): `40ff8000` when the card answered command 8 with the pattern it was sent, `00ff8000` when it did not (a card from before the second version of the specification; send command 0 again
first). Bit 30 says that the program knows cards that count in sectors, bits 23:15 name every voltage from 2.7 to 3.6 V. Bit 31 of the reply: the card is ready; bit 30: it counts in sectors. Command 55 before it takes the card's
address in bits 31:16, which is 0 until command 3 has given one. Any pattern does for command 8: `0x155` is used too (F).

Divider 239 at 144 MHz, 600 kHz, over the 400 kHz of the specification, also works for identifying (F, in the cameras as sold).

## A command

1. `SD_CMD` (`0x9898`) = number + `0x40`; `SD_ARG` (`0x989c`) = argument.
2. Acknowledge bit 17. `SD_REPLYADR` (`0x988c`) = `0x2000`.
3. Write the kind of reply to `SD_EVENT` (`0x9884`): it goes.
4. Wait for bit 17 of `SD_CON` (`0x9880`); read the reply in `SD_ARG`; acknowledge. Bit 19 set: no reply.

## Reading sectors

1. Invalidate the buffer's cache lines. `SD_DMAADR` (`0x9890`) = address, acknowledge bit 15, `SD_DMALEN` (`0x9894`) = 512; then **`SD_EVENT` (`0x9884`) = `0x10`: bit 4, receive, in a write of its own, before the command**; clear bit 1 of `SD_CON` (`0x9880`).
   The writes of `SD_EVENT` that follow are of the whole register with bit 4 clear (the kind of reply of step 2, the acknowledges), and **they do not take the receiving back**: it waits for its data (F: the BootROM's order, `0x10` alone, then the kind of reply alone, then the acknowledge; run so in an emulator built on that reading. **Not measured on a camera**: what the controller does with bit 4 written together with the kind of reply, or after the command, is not known. With no receiving set before a command 17 the emulator's card answers the command and no data comes).
2. Then the command: 17 for one, 18 for many.
3. Wait for bit 15 of `SD_CON`, acknowledge; bit 16: error.
4. For each further sector of 18 do step 1 again **at once**: the card sends the next one without waiting (G; M: done so, it works). At the end command 12.

## Writing sectors

The other way round: the command first, then the data (F, M).

1. Write the buffer's cache lines back ([cpu.md](cpu.md#caches-and-dma)). The buffer is at an address that is a multiple of 16 (F: data elsewhere is copied to such a buffer first).
2. The command: 24 for one sector, 25 for many, with the sector as for reading; reply 1. Wait for bit 17 as for any command.
3. Clear bit 1 of `SD_CON` (`0x9880`) when nothing has cleared it since the set-up, that is when no reading and no step 6 came before ([why](#bit-1-of-0x9880-during-a-transfer); the cameras as sold do not write `SD_CON` here, F, and never come here with it set). `SD_DMAADR` (`0x9890`) = address, acknowledge bit 15, `SD_DMALEN` (`0x9894`) = 512, then set **bits 4 and 5** of `SD_EVENT` (`0x9884`) (`0x30`): the sector goes.
4. Wait for bit 15 of `SD_CON`, acknowledge. Bits 22:21 must read 2: the card took the sector. Anything else is an error.
5. For each further sector of 25, steps 3 and 4 again. At the end command 12 (reply 5).
6. Wait until the card has programmed: set bit 1 of `SD_CON`, wait for bit 20, clear bit 1. Then command 13, with the card's address, until bits 12:9 of its reply are 4 (`reply & 1e00` = `0x800`): the card takes commands again.

Step 6 after each sector of 24, or once after the command 12 that ends a 25 (F does the second, and only when the next access is not the next sector of the same writing). The end of a long write may take 207 ms (M).
With bit 4 alone in step 3 the controller waits for data from the card and bit 15 never comes; setting bit 1 of `SD_CON` (`0x9880`) does not send anything.

### Bit 1 of `0x9880` during a transfer

The set-up leaves bit 1 **set** (`0x42`). A reading clears it (step 1 there), and so does the end of step 6 here; the sending of step 3 does not touch it in the cameras as sold (F, all three). So a sector is sent with bit 1 clear when a reading or
a wait came before it, as in every writing seen to work (M: in the code that writes on the camera, a reading or that wait always comes first), and with bit 1 still set when a program writes straight after the set-up. **Whether a sector goes
with bit 1 set is not known** (?), nor whether a reading works with it set: to be on the known side, clear bit 1 before the first transfer: step 1 of a reading does it, and step 3 of a writing has it for the writing that comes first.

## Example

The set-up, the card made ready, and sector 0 read to `0x02100000`. For a card that answers command 8 and counts in sectors. Nothing is written to the card. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it.
Every wait here needs an end, and the loop of command 41 a feed of the watchdog: left out.

```
    .macro  cmd number, kind                # the argument in r4; the reply comes in r3
    l.addi  r3, r0, \number + 0x40
    l.addi  r5, r0, \kind
    l.jal   sd_command
    .endm
    clrb    CLK_GAT0, CLK_GAT0_SD           # clock gate 22
    setb    ARB_00, 0x1000
    setb    PMUX_CON1, PMUX_CON1_SD         # pin mux 7 = 1
    setb    GPIOA_FEN, 7                    # PA0-PA2 the peripheral's, pull-ups
    setb    GPIOA_PU, 7
    clrb    GPIOA, 4                        # PA2 a low output, PA1 an input
    clrb    GPIOA_DIR, 4
    setb    GPIOA_DIR, 2
    wr      SD_CON, 0
    wr      SD_CON, 0x42
    wr      SD_BAUD, 239                    # 600 kHz at 144 MHz, for identifying
    wr      SD_EVENT, 0
    setb    SD_CON, SD_CON_EN
    wait    10                              # the card's clock runs; command 0 only then

    l.addi  r4, r0, 0
    cmd     0, 2
    l.addi  r4, r0, 0x1aa
    cmd     8, 1
1:  l.addi  r4, r0, 0                       # 55, then 41, until bit 31 of the reply
    cmd     55, 1
    li      r4, 0x40ff8000
    cmd     41, 1
    l.sfgesi r3, 0
    l.bf    1b
    l.addi  r4, r0, 0
    cmd     2, 3
    l.addi  r4, r0, 0
    cmd     3, 1
    l.srli  r7, r3, 16                      # the card's address: bits 31:16 of the reply
    l.slli  r7, r7, 16
    l.or    r4, r7, r0
    cmd     9, 3
    l.or    r4, r7, r0
    cmd     7, 5
    l.addi  r4, r0, 512
    cmd     16, 1
    wr      SD_BAUD, 5                      # 24 MHz at 144 MHz

    wr      DCACHE_LEN, 31                  # reading: 1: the buffer's 32 cache lines invalidated
    wr      DCACHE_WBINVADR, 0x02100000
    wr      SD_DMAADR, 0x02100000
    wr      SD_EVENT, SD_EVENT_CLRDATA      #    acknowledge bit 15
    wr      SD_DMALEN, 512
    wr      SD_EVENT, SD_EVENT_RECV         #    bit 4, receive: a write of its own, before the command; the later writes do not take it back
    clrb    SD_CON, SD_CON_BUSYWATCH
    l.addi  r4, r0, 0                       # 2: command 17, sector 0
    cmd     17, 1
2:  l.mfspr r3, r0, SD_CON                  # 3: wait for bit 15; bit 16 then says: error
    l.andi  r4, r3, SD_CON_DATADONE
    l.sfeqi r4, 0
    l.bf    2b
    wr      SD_EVENT, SD_EVENT_CLRDATA
    wr      DCACHE_LEN, 31                  #    invalidated again before the CPU looks
    wr      DCACHE_WBINVADR, 0x02100000
    l.j     sd_end

sd_command:                                 # number + 0x40 in r3, argument in r4, kind of reply in r5
    l.mtspr r0, r3, SD_CMD                  # 1
    l.mtspr r0, r4, SD_ARG
    l.movhi r3, 2                           # 2: acknowledge bit 17
    l.mtspr r0, r3, SD_EVENT
    l.addi  r3, r0, 0x2000
    l.mtspr r0, r3, SD_REPLYADR
    l.mtspr r0, r5, SD_EVENT                # 3: it goes
3:  l.mfspr r3, r0, SD_CON                  # 4: wait for bit 17; bit 19 says: no reply
    l.srli  r3, r3, 17
    l.andi  r3, r3, 5
    l.sfeqi r3, 0
    l.bf    3b
    l.mfspr r3, r0, SD_ARG                  #    the reply
    l.movhi r4, 2
    l.mtspr r0, r4, SD_EVENT
    l.jr    r9
sd_end:
```

Run in an emulator of this camera, whose controller and card are its author's reading of these
registers: the 512 bytes at `0x02100000` were the card image's first sector, after 10 commands, and
the log had no complaint.
The emulator does not look at the divider.
**Run on the camera**: sector 0 of its card, `55 aa` at its end.

## Rates

Bus at 48 MHz on one line (divider 2 at 144 MHz): 6 MB/s. What a card reaches on this camera was not measured with care.

## Traps

- Cards up to 2 GB count in bytes, larger ones in sectors: bit 30 of the reply to command 41 (G).
- A card pulled out answers nothing: bit 19, or no end; every wait needs a limit.
- A camera that still has its original firmware erases its flash when it finds a certain file on the card: [../camera/board.md](../camera/board.md#what-must-not-be-done).

**Sources.** [The controller on the other cameras](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/sd.md), [writing](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/sd-write.md), both by [matu6968](https://github.com/matu6968/appotech-sdk); [the card's pins on this camera](../../../re/sd-pins.md).
