# UART

One UART, 8 bits, no parity, 1 stop bit; no register is known that changes that (F).

| Register | Meaning |
|---|---|
| `UART0_CON` (`0x9080`) | control: bit 4 on. 0 while it is set up |
| `UART0_BAUD` (`0x9084`) | divider: CPU clock / rate − 1. For 115200: **1249** (`4e1`) at 144 MHz, **832** (`0x340`) at 96 MHz (96,000,000 / 115200 − 1 = 832.3). Write only |
| `UART0_DATA` (`0x9088`) | data: write to send, read what came |
| `UART0_STA` (`0x908c`) | status: bit 0 a byte has come, bit 1 the byte is sent. Write `0x10` to acknowledge the first, `1` the second, `0x30` at the set-up |
| `PMUX_CON0` (`0x8340`) 9:5 | pin of the output; 6 PA7, 0 none |
| `PMUX_CON0` 4:0 | pin of the input |

Interrupt line 8, for received bytes (F, not tried). Its clock gate is bit 19 of `CLK_GAT0`
(`0x8840`) (M: with it set a byte is never sent); a program finds it open unless something closed
it.

**To set it up** for sending on PA7 at 115200 (F: the first writes of the cameras as sold): `PMUX_CON0` (`0x8340`) bits 9:5 = 6 and 4:0 = 0; set bit 7 of `GPIOA_FEN` (`0x8100`); clear bit 7 of `GPIOA_DIR` (`0x8040`); `UART0_BAUD` (`0x9084`) = 1249 with the CPU at 144 MHz, 832 at 96 MHz; set bits 5:4 of `UART0_STA` (`0x908c`); set bit 4 of `UART0_CON` (`0x9080`).
**The divider counts from the CPU's clock** (F: the 1249 is written with the clock at 144 MHz; I for other clocks, by the formula). A program started over USB runs at 96 MHz ([boot.md](boot.md#state-when-a-program-starts)): 1249 there gives 76800, two thirds of the rate wanted. Write the divider again after each [change of the clock](clocks-power.md#pll1-the-cpus-clock). The pin's "in use" bit (bit 7 of `GPIOA_USE` (`0x8380`), [gpio.md](gpio.md#registers-of-a-bank)) is **not** part of this set-up: the cameras as sold leave it alone for the UART (F). Setting it is harmless as far as known, and not needed.

**To send a byte**: write `UART0_DATA` (`0x9088`); wait for bit 1 of `UART0_STA` (`0x908c`) (the byte is sent); write 1 to `UART0_STA`.

There is no queue (FIFO) known: one byte at a time each way. A byte takes 87 us at 115200.

## Example

The set-up for PA7 at 115200, a byte sent, a byte received. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it.

```
    field   PMUX_CON0, PMUX_CON0_UARTTX | PMUX_CON0_UARTRX, PMUX_CON0_UARTTX_PA7 # pin mux: output (bits 9:5) = 6, PA7; input (bits 4:0) = 0, none
    setb    GPIOA_FEN, 0x80         # PA7 is the peripheral's
    clrb    GPIOA_DIR, 0x80         # and an output
    wr      UART0_BAUD, 1249        # divider: 144,000,000 / 115200 - 1
    setb    UART0_STA, 0x30
    setb    UART0_CON, UART0_CON_EN # on

    l.addi  r3, r0, 'A'             # send a byte
    l.mtspr r0, r3, UART0_DATA
1:  l.mfspr r4, r0, UART0_STA       # wait for bit 1: it is sent
    l.andi  r4, r4, UART0_STA_TX
    l.sfeqi r4, 0
    l.bf    1b
    l.addi  r4, r0, UART0_STA_CLRTX # acknowledge
    l.mtspr r0, r4, UART0_STA

2:  l.mfspr r4, r0, UART0_STA       # receive a byte: wait for bit 0
    l.andi  r4, r4, UART0_STA_RX
    l.sfeqi r4, 0
    l.bf    2b
    l.mfspr r5, r0, UART0_DATA      # the byte, to r5
    l.addi  r4, r0, UART0_STA_CLRRX # acknowledge
    l.mtspr r0, r4, UART0_STA
```

The set-up and the sending were run in an emulator of this camera: the `A` left by PA7, and the
emulator, which computes the rate from the clock and the divider, gave 115200 baud. The receiving
was **assembled, not run**: the emulator's UART never receives, and on this camera
no input pin is known ([below](#on-this-camera)), so that loop waits for ever there: give it an end.
**Run on the camera**, the sending: bit 1 of `UART0_STA` came 11966 cycles after the byte was
written, about ten bits of 1250. Nobody has read the pin.

## On this camera

**After the cameras as sold have started, the output is on no pin**: they send their first lines on PA7, then take the pin back for the LED by clearing bit 7 of `GPIOA_FEN` (`0x8100`), with `PMUX_CON0` (`0x8340`) and the UART left as they were (F). A program loaded by them inherits that: to send on PA7 it sets bit 7 of `GPIOA_FEN` again (and clears bit 7 of `GPIOA_DIR` (`0x8040`)).

**PA7** is the one pin known to carry the output, and it is also the blue LED and the printer's paper sensor: a program that prints on paper must take the pin back (pin mux 2 = 0, the pin made a plain input,
[../camera/printer.md](../camera/printer.md)), and one that wants the LED steady should not send text. **Nobody has read this output on a camera**: no pad for it is known. No input is connected as far as known; the ROM's
serial loader (`S`, then `:`) needs pins that this board does not have in the right state ([boot.md](boot.md#the-roms-sources)).

Other link to a computer: [usb.md](usb.md). There is no link from camera to camera.

**Sources.** [Where the routines are in the original firmware](../../../re/reference-sources.md).
