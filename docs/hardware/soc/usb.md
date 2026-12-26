# USB

A device controller for USB 2.0, high speed (480 Mbit/s) and full speed: a Mentor **MUSB**, whose byte registers follow the public manuals of that core (O: compared register by register on another camera).
As described here it runs on the camera (M) as disk, webcam, microphone and a link of its own to a computer. As a host: not known to be possible.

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
| `TXMAXP` `0xa040`, `RXMAXP` `0xa050` | largest packet, 13 bits |
| `RXCOUNT` `0xa060` | length of the packet there |
| `FADDR` `0xa000` | the device's address |
| `INTRTXE` `0xa018`, `INTRRXE` `0xa020`, `INTRUSBE` `0xa02c` | which events reach line 15 |
| `RXCSRL` `0xa058` | 0 packet there, 2 overrun, 4 drop, 5 stall, 6 stall sent, 7 next is DATA0 |

Endpoints 0 to 6 exist, each way (O).

## Packets

**No DMA to the RAM**: packets are in a memory of 4 KiB at `0x8000`–`0x8fff` that the CPU reads and writes in words (O). A layout that works (M):

| Addresses | Endpoint |
|---|---|
| `0x8000` | 0, 64 bytes |
| `0x8040`, `0x8240` | 1, both ways: only for a protocol where the two never meet |
| `0x8800`, `0x8a00` | 2 and 3 to the computer, by turns |
| `0x8c40`, `0x8440` | 4 to the computer, isochronous. **Its second buffer is `0x800` below the first**, not `0x200` above |

`0x9850` + 8 (n − 1) says where endpoint n (1 to 4) sends from, `0x9854` where endpoint 1 receives. Each has two buffers used in turn; the second is `0x200` above the first, but for an isochronous endpoint. After
the BootROM `0x9850` = `0x8040` and `0x9854` = `0x8240`, the others 0.

**Opening endpoint n**: `INDEX` = n. To the computer: buffer address in `0x9850` + 8 (n − 1); `TXMAXP` = packet size; `TXCSRH` = `0x60` isochronous, else 0 (and `0x20` before the first bulk packet is sent);
bit n of `INTRTXE`. From the computer (endpoint 1): `0x9854` = address; `RXMAXP`; `RXCSRH` (`0xa05c`) = 0; bit 1 of `INTRRXE`.

**Sending on endpoint n**: wait until bit 0 of `TXCSRL` is 0; bit 19 + n of `0x9844` says which buffer is next; store the packet there in words; `0x9844` = length | 1 << (13 + n); set bit 0 of `TXCSRL`. The bit goes back at once, when the packet has moved to the
second stage: the packet is out when bit 1 is 0 too.

**Receiving on endpoint 1**: bit 0 of `RXCSRL`; length in `RXCOUNT`; bit 26 of `0x9844` says which buffer; load; clear bit 0.

**Endpoint 0** (`INDEX` = 0; bits of `CSR0` as above):

- A request: bit 0 of `CSR0` is set and `RXCOUNT` is 8. Read the 8 bytes at `0x8000`, then set bit 6 ("taken"). To refuse it set bits 6 and 5.
- **Answering** (data to the computer): once bit 6 is written, for each packet of at most 64 bytes: wait until bits 1 and 4 of `CSR0` read 0; write the bytes one by one to `0xa080`; write `CSR0` = `0x02`, or `0a` (bits 1 and 3)
  for the last packet. If the answer is shorter than asked and a multiple of 64, a last empty packet is sent the same way.
- A request with no data: do it, then `CSR0` = `0x48` (bits 6 and 3).
- Data from the computer: after the request set bit 6; at each packet (bit 0 again) read `RXCOUNT` bytes one by one from `0xa080`; set bit 6, with bit 3 after the last.
- Bit 2 read as 1 (a stall went out): write `CSR0` = 0. Bit 4 (the computer gave up): write `0x80`.
- "Set address": write `FADDR` only when the request's status stage is over, which shows as the next event of endpoint 0 with bits 1, 3 and 4 of `CSR0` clear, or as the next request.

**The program must read `INTRUSB`, `INTRTX` and `INTRRX` again and again**, in an interrupt or in its loop: reading is what clears them, bit 2 of `INTRUSB` is the only sign of a bus reset (after which the address is 0 and
the endpoints must be opened again), and bit 0 of `INTRTX` is endpoint 0's event. (M: a device served this way, by polling, is found by computers.)

## Start

The core needs the transceiver first. The order is the BootROM's (`0x105d20`) and works from a program (M):

| Step | Write | Then wait |
|---|---|---|
| 1 | clear bit 1 of `0x0018` if the handler is not ready; clear bit 15 of `0x4800` | |
| 2 | set bit 31 of `0x884c` | |
| 3 | `0x9840`: set bit 16 | 1 ms |
| 4 | `0x9840` = (old & `fc0df3ff`) \| `0x1080` | 1 ms |
| 5 | `0x9840`: set bit 6 | 10 ms |
| 6 | `0x9840`: set bit 0 | 1 ms |
| 7 | `0x9840`: set bit 2 | 1 ms |
| 8 | `0x9870` bits 31:30 = 2 | |
| 9 | `0x8850`: set bits 25:24, clear bit 27 | |
| 10 | clear bit 0 of `0x8844` (the clock gate); clear bit 6 of `POWER` | 100 ms |
| 11 | clear bit 0 of `0xd840`; `0xd804` = `1f` | until bit 3 of `0xd804` is set, 1 s at most |
| 12 | `0xd800` = `f0`; `0xd808` = 0; set bits 12:11 of `0xd80c` | |
| 13 | `0x984c` = `0x8000` | |
| 14 | the core: `INTRTXE` = 1, `INTRRXE` = 0, `INTRUSBE` = 7; then `POWER` = `0x60`: the computer sees the device | |

### Example

The 14 steps, for a program that polls. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros. What comes after them, the requests of endpoint 0, is a program of its own and is not shown.

```
    clrb    0x0018, 2                       # 1
    clrb    0x4800, 0x8000
    setb    0x884c, 0x80000000              # 2
    setb    0x9840, 0x10000                 # 3
    wait    1
    field   0x9840, ~0xfc0df3ff, 0x1080     # 4: (old & fc0df3ff) | 0x1080
    wait    1
    setb    0x9840, 0x40                    # 5
    wait    10
    setb    0x9840, 1                       # 6
    wait    1
    setb    0x9840, 4                       # 7
    wait    1
    field   0x9870, 0xc0000000, 0x80000000  # 8: bits 31:30 = 2
    setb    0x8850, 0x03000000              # 9
    clrb    0x8850, 0x08000000
    clrb    0x8844, 1                       # 10: the clock gate
    clrb    0xa004, 0x40
    wait    100
    clrb    0xd840, 1                       # 11
    wr      0xd804, 0x1f
    l.addi  r5, r0, 1000                    #     until bit 3 of 0xd804, 1 s at most
1:  wait    1
    l.mfspr r3, r0, 0xd804
    l.andi  r3, r3, 8
    l.sfnei r3, 0
    l.bf    2f
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    1b
2:  wr      0xd800, 0xf0                    # 12
    wr      0xd808, 0
    setb    0xd80c, 0x1800
    wr      0x984c, 0x8000                  # 13
    wr      0xa018, 1                       # 14: INTRTXE, INTRRXE, INTRUSBE
    wr      0xa020, 0
    wr      0xa02c, 7
    wr      0xa004, 0x60                    #     POWER: the computer sees the device
#   from here on read 0xa028, 0xa008 and 0xa010 again and again
```

Run in an emulator of this camera only, with its model of a computer on the cable: the 14 steps went through without a complaint, bit 3 of `0xd804` came at the first look, and after the last write the model's computer reset the bus (bit 2 of `0xa028`) and
sent its first request to endpoint 0 (bit 0 of `0xa008`, bit 0 of `CSR0`, 8 in `RXCOUNT`, and at `0x8000` the bytes `80 06 00 01 00 00 12 00`, which ask for the device's description). The emulator's controller is its author's guess. **Not run on a camera.**

The ROM also sets bit 8 of `0x9840` after step 7 when bit 0 of the third [factory word](clocks-power.md#factory-words) (probably eFuse) is 1. What the bits of `0x9840` are is not known; another order with other values exists
(F, from `0x21307400`) and was not tried. To let go of the bus: clear bit 6 of `POWER`; for good, also bits 0, 2, 18, 19 of `0x9840`.

## Speed

A loop that only sends was measured at 44 MB/s; what limits a program is the CPU's copy: 8 us for 512 bytes from the cache, much more from RAM (O).

## The other controller

`0xd800`–`0xd850`: the ROM has a second set of USB routines (`0x105c68`, line 29) for a controller with a command register (`0xd810`) in place of the MUSB's. The loader starts and watches both: it serves the first when bits 31:30 of `0x9840` are 0, the second when bits 9:8 of `0xd800` are (`0x1038cc`, F). Whether this camera's connector is on the second, or on nothing, is not known.
`0xd840`–`0xd850` copy a packet between two addresses: control, address, address, length less one, and bit 0 of `0xd844` when done (F, not tried).

## Traps

- Endpoint 1's two directions share buffers. A wait for its sending to finish may never end if the computer's next request is already there (O).
- Change of the CPU's clock with USB up: see [clocks-power.md](clocks-power.md#pll1-the-cpus-clock).
- The answer to "set address" counts only after the status stage: write `FADDR` then (G, M).

**Sources.** [The core compared with the MUSB's manual on another camera](../../../re/soc/usb-musb.md).
