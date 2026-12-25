# USB

A device controller for USB 2.0, high speed (480 Mbit/s) and full speed: a Mentor **MUSB**, whose byte registers follow the public manuals of that core (O: compared register by register on another camera,
[usb-musb.md](../../../re/soc/usb-musb.md)). Our driver [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) runs on the camera (M) as disk, webcam, microphone and debug link. As a host: not known to be possible.

What the camera looks like to a computer: [../camera/board.md](../camera/board.md#usb).

## Registers of the core

Byte register n of the manual is at `0xa000` + 4 n; 16-bit ones are two bytes. The table is in [registers.md](registers.md); names and bits are the manual's.

| Register | Bits that matter |
|---|---|
| `POWER` `0xa004` | 6 connect, 5 allow high speed, 4 high speed is on |
| `INTRTX` `0xa008`, `INTRRX` `0xa010`, `INTRUSB` `0xa028` | what happened; **reading clears** (O); `INTRUSB`: 0 suspend, 1 resume, 2 reset |
| `INDEX` `0xa038` | endpoint whose registers show from `0xa040` to `0xa064` |
| `CSR0` `0xa048`, endpoint 0 | read: 0 packet there, 2 stall sent, 4 setup ended early. Written: 1 packet to send, 3 last data, 5 stall, 6 packet taken, 7 "ended early" seen |
| `TXCSRL` `0xa048` | 0 packet to send, 1 buffer not empty, 2 underrun, 3 drop, 4 stall, 5 stall sent, 6 next is DATA0 |
| `TXCSRH` `0xa04c` | 5 sending, 6 isochronous |
| `RXCSRL` `0xa058` | 0 packet there, 2 overrun, 4 drop, 5 stall, 6 stall sent, 7 next is DATA0 |

Endpoints 0 to 6 exist, each way (O).

## Packets

**No DMA to the RAM**: packets are in a memory of 4 KiB at `0x8000` that the CPU reads and writes in words (O). Our layout:

| Addresses | Endpoint |
|---|---|
| `0x8000` | 0, 64 bytes |
| `0x8040`, `0x8240` | 1, both ways: only for a protocol where the two never meet |
| `0x8800`, `0x8a00` | 2 and 3 to the computer, by turns |
| `0x8c40`, `0x8440` | 4 to the computer, isochronous. **Its second buffer is `0x800` below the first**, not `0x200` above |

`0x9850`, `0x9858`, `0x9860`, `0x9868` say where the pair of endpoints 1 to 4 is, `0x9854` where endpoint 1 receives. Each has two buffers used in turn.

**Sending on endpoint n**: wait until bit 0 of `TXCSRL` is 0; bit 19 + n of `0x9844` says which buffer is next; store the packet there in words; `0x9844` = length | 1 << (13 + n); set bit 0 of `TXCSRL`. The bit goes back at once, when the packet has moved to the
second stage: the packet is out when bit 1 is 0 too.

**Receiving on endpoint 1**: bit 0 of `RXCSRL`; length in `RXCOUNT`; bit 26 of `0x9844` says which buffer; load; clear bit 0.

**Endpoint 0**: the setup packet is read at `0x8000`, its data byte by byte through `0xa080`.

## Start

The core needs the transceiver first. Our order, the BootROM's (`0x105d20`; M): mask line 15; bit 31 of `0x884c`; `0x9840` in five steps with waits of 1, 1, 10, 1, 1 ms; `0x9870` 31:30 = 2; `0x8850` 25:24 = 3 with bit 27 cleared; open bit 0 of `0x8844`; 100 ms;
`0xd804` = `1f` and wait for its bit 3; `0xd800` = `f0`, `0xd808` = 0, bits 12:11 of `0xd80c`; `0x984c` = `8000`; then the core. The stock firmware's order differs (`0x0202cee8`), it writes `0x9840` from `21307400`. What the bits of `0x9840` are is not known.

## Speed

A loop that only sends was measured at 44 MB/s; what limits a program is the CPU's copy: 8 us for 512 bytes from the cache, much more from RAM (O).

## The other controller

`0xd800`–`0xd850`: the ROM has a second set of USB routines (`0x105c68`, line 29) for a controller with a command register (`0xd810`) in place of the MUSB's. The loader starts and watches both: it serves the first when bits 31:30 of `0x9840` are 0, the second when bits 9:8 of `0xd800` are (`0x1038cc`, F). Whether this camera's connector is on the second, or on nothing, is not known.
`0xd840`–`0xd850` copy a packet between two addresses: control, address, address, length less one, and bit 0 of `0xd844` when done (F). The stock firmware has the copy routine; no caller was found.

## Traps

- Endpoint 1's two directions share buffers. A wait for its sending to finish may never end if the computer's next request is already there (O).
- Change of the CPU's clock with USB up: see [clocks-power.md](clocks-power.md#pll1-the-cpus-clock).
- The answer to "set address" counts only after the status stage (G, and in our driver).
