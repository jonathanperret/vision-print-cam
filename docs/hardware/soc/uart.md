# UART

One UART, 8 bits, no parity, 1 stop bit; no register is known that changes that (F).

| Register | Meaning |
|---|---|
| `0x9080` | control: bit 4 on. 0 while it is set up |
| `0x9084` | divider: 144 MHz / rate − 1; 1249 (`4e1`) for 115200. Write only |
| `0x9088` | data: write to send, read what came |
| `0x908c` | status: bit 0 a byte has come, bit 1 a byte has gone. Write `10` to acknowledge the first, `1` the second, `30` at the set-up |
| `0x8340` 9:5 | pin of the output; 6 PA7, 0 none |
| `0x8340` 4:0 | pin of the input |

Interrupt line 8, for received bytes (F, not tried).

**To set it up** for sending on PA7 at 115200 (F: the first writes of the cameras as sold): `0x8340` bits 9:5 = 6 and 4:0 = 0; set bit 7 of `0x8100`; clear bit 7 of `0x8040`; `0x9084` = 1249; set bits 5:4 of `0x908c`; set bit 4 of `0x9080`.
The divider counts from the CPU's clock, so set it once that is at 144 MHz. The pin's "in use" bit (bit 7 of `0x8380`, [gpio.md](gpio.md#registers-of-a-bank)) is **not** part of this set-up: the cameras as sold leave it alone for the UART (F). Setting it is harmless as far as known, and not needed.

**To send a byte**: write `0x9088`; wait for bit 1 of `0x908c`; write 1 to `0x908c`.

There is no queue (FIFO) known: one byte at a time each way. A byte takes 87 us at 115200.

## On this camera

**After the cameras as sold have started, the output is on no pin**: they send their first lines on PA7, then take the pin back for the LED by clearing bit 7 of `0x8100`, with `0x8340` and the UART left as they were (F). A program loaded by them inherits that: to send on PA7 it sets bit 7 of `0x8100` again (and clears bit 7 of `0x8040`).

**PA7** is the one pin known to carry the output, and it is also the blue LED and the printer's paper sensor: a program that prints on paper must take the pin back (pin mux 2 = 0, the pin made a plain input,
[../camera/printer.md](../camera/printer.md)), and one that wants the LED steady should not send text. **Nobody has read this output on a camera**: no pad for it is known. No input is connected as far as known; the ROM's
serial loader (`S`, then `:`) needs pins that this board does not have in the right state ([boot.md](boot.md#the-roms-sources)).

Other link to a computer: [usb.md](usb.md). There is no link from camera to camera.

**Sources.** [Where the routines are in the original firmware](../../../re/reference-sources.md).
