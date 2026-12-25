# UART

One UART, 8 bits, no parity, 1 stop bit as far as the stock firmware sets it. Stock `0x02028da8`–`0x02028f48` (F), [console.rs](../../../rust-sdk/jt5295/src/console.rs).

| Register | Meaning |
|---|---|
| `0x9080` | control: bit 4 on. 0 while it is set up |
| `0x9084` | divider: 144 MHz / rate − 1; 1249 (`4e1`) for 115200. Write only |
| `0x9088` | data: write to send, read what came |
| `0x908c` | status: bit 0 a byte has come, bit 1 a byte has gone. Write `10` to acknowledge the first, `1` the second, `30` at the set-up |
| `0x8340` 9:5 | pin of the output; 6 PA7, 0 none |
| `0x8340` 4:0 | pin of the input |

Interrupt line 8, for received bytes; the stock firmware sets a handler and leaves it off.

**To send a byte**: write `0x9088`; wait for bit 1 of `0x908c`; write 1 to `0x908c`.

There is no queue known: one byte at a time each way. A byte takes 87 us at 115200.

## On this camera

The BootROM and the stock firmware send their messages on **PA7**, 115200, from power-on. PA7 is also the blue LED and the paper sensor, so our programs give the UART no pin and use the USB log instead. No input is connected as far as known; the ROM's
serial loader (`S`, then `:`) needs pins that this board does not have in the right state ([boot.md](boot.md#the-roms-sources)).

Other link to a computer: [usb.md](usb.md). There is no link from camera to camera.
