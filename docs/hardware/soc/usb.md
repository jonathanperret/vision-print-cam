# USB

A device controller for USB 2.0, high speed (480 Mbit/s) and full speed: a Mentor **MUSB**, whose byte registers follow the public manuals of that core (G; M for those the device below uses).
As described here it runs on the camera (M) as disk, webcam, microphone and a link of its own to a computer. As a host: not known to be possible.

What the camera looks like to a computer: [../camera/board.md](../camera/board.md#usb).

## Registers of the core

Byte register n of the manual is at `0xa000` + 4 n; 16-bit ones are two bytes. The table is in [registers.md](registers.md); names and bits are the manual's.

| Register | Bits that matter |
|---|---|
| `USB0_POWER` (`0xa004`) | 6 connect, 5 allow high speed, 4 high speed is on |
| `USB0_INTRTX` (`0xa008`), `USB0_INTRRX` (`0xa010`), `USB0_INTRUSB` (`0xa028`) | what happened; **reading clears** (G; M for `USB0_INTRUSB`); `USB0_INTRUSB`: 0 suspend, 1 resume, 2 reset |
| `USB0_INDEX` (`0xa038`) | endpoint whose registers show from `USB0_TXMAXP` (`0xa040`) to `USB0_RXCOUNTH` (`0xa064`) |
| `CSR0`: `USB0_TXCSRL` (`0xa048`) with endpoint 0 | read: 0 packet there, 2 stall sent, 4 setup ended early. Written: 1 packet to send, 3 last data, 5 stall, 6 packet taken, 7 "ended early" seen |
| `USB0_TXCSRL` | 0 packet to send, 1 buffer not empty, 2 underrun, 3 drop, 4 stall, 5 stall sent, 6 next is DATA0 |
| `USB0_TXCSRH` (`0xa04c`) | 5 sending, 6 isochronous |
| `USB0_TXMAXP`, `USB0_RXMAXP` (`0xa050`) | largest packet, 13 bits |
| `USB0_RXCOUNT` (`0xa060`) | length of the packet there |
| `USB0_FADDR` (`0xa000`) | the device's address |
| `USB0_INTRTXE` (`0xa018`), `USB0_INTRRXE` (`0xa020`), `USB0_INTRUSBE` (`0xa02c`) | which events reach line 15 |
| `USB0_RXCSRL` (`0xa058`) | 0 packet there, 2 overrun, 4 drop, 5 stall, 6 stall sent, 7 next is DATA0 |

Endpoints 0 to 6 exist, each way (M: the packet size of 1 to 6 keeps what is written both ways, that of 7 reads 0; packets were not sent on 5 and 6).

## Packets

**No DMA to the RAM**: packets are in a memory at `0x8000` that the CPU reads and writes in words (M); it ends at `0x8fff` (M). A layout that works (M):

| Addresses | Endpoint |
|---|---|
| `0x8000` | 0, 64 bytes |
| `0x8040`, `0x8240` | 1, both ways: only for a protocol where the two never meet |
| `0x8800`, `0x8a00` | 2 and 3 to the computer, by turns |
| `0x8c40`, `0x8440` | 4 to the computer, isochronous. **Its second buffer is `0x800` below the first**, not `0x200` above |

`USBEP_TXADR1` (`0x9850`) + 8 (n − 1) says where endpoint n (1 to 4) sends from, `USBEP_RXADR1` (`0x9854`) where endpoint 1 receives. Each has two buffers used in turn; the second is `0x200` above the first, but for an isochronous endpoint. After
the BootROM `USBEP_TXADR1` = `0x8040` and `USBEP_RXADR1` = `0x8240`, the others 0.

**Opening endpoint n**: `USB0_INDEX` (`0xa038`) = n. To the computer: buffer address in `USBEP_TXADR1` (`0x9850`) + 8 (n − 1); `USB0_TXMAXP` (`0xa040`) = packet size; `USB0_TXCSRH` (`0xa04c`) = `0x60` isochronous, else 0 (and `0x20` before the first bulk packet is sent);
bit n of `USB0_INTRTXE` (`0xa018`). From the computer (endpoint 1): `USBEP_RXADR1` (`0x9854`) = address; `USB0_RXMAXP` (`0xa050`); `USB0_RXCSRH` (`0xa05c`) = 0; bit 1 of `USB0_INTRRXE` (`0xa020`).

**Sending on endpoint n**: wait until bit 0 of `USB0_TXCSRL` (`0xa048`) is 0; bit 19 + n of `USBEP_PKT` (`0x9844`) says which buffer is next; store the packet there in words; `USBEP_PKT` = length | 1 << (13 + n); set bit 0 of `USB0_TXCSRL`. The bit goes back at once, when the packet has moved to the
second stage: the packet is out when bit 1 is 0 too.

**Receiving on endpoint 1**: bit 0 of `USB0_RXCSRL` (`0xa058`); length in `USB0_RXCOUNT` (`0xa060`); bit 26 of `USBEP_PKT` (`0x9844`) says which buffer; load; clear bit 0.

**Endpoint 0** (`USB0_INDEX` (`0xa038`) = 0; bits of `CSR0` as above):

- A request: bit 0 of `CSR0` is set and `USB0_RXCOUNT` (`0xa060`) is 8. Read the 8 bytes at `0x8000`, then set bit 6 ("taken"). To refuse it set bits 6 and 5.
- **Answering** (data to the computer): once bit 6 is written, for each packet of at most 64 bytes: wait until bits 1 and 4 of `CSR0` read 0; write the bytes one by one to `USB0_FIFO0` (`0xa080`); write `CSR0` = `0x02`, or `0a` (bits 1 and 3)
  for the last packet. If the answer is shorter than asked and a multiple of 64, a last empty packet is sent the same way.
- A request with no data: do it, then `CSR0` = `0x48` (bits 6 and 3).
- Data from the computer: after the request set bit 6; at each packet (bit 0 again) read `USB0_RXCOUNT` bytes one by one from `USB0_FIFO0`; set bit 6, with bit 3 after the last.
- Bit 2 read as 1 (a stall went out): write `CSR0` = 0. Bit 4 (the computer gave up): write `0x80`.
- "Set address": write `USB0_FADDR` (`0xa000`) only when the request's status stage is over, which shows as the next event of endpoint 0 with bits 1, 3 and 4 of `CSR0` clear, or as the next request.

**The program must read `USB0_INTRUSB` (`0xa028`), `USB0_INTRTX` (`0xa008`) and `USB0_INTRRX` (`0xa010`) again and again**, in an interrupt or in its loop: reading is what clears them, bit 2 of `USB0_INTRUSB` is the only sign of a bus reset (after which the address is 0 and
the endpoints must be opened again), and bit 0 of `USB0_INTRTX` is endpoint 0's event. (M: a device served this way, by polling, is found by computers.)

## Start

The core needs the transceiver first. The order is the BootROM's (`0x105d20`) and works from a program (M):

| Step | Write | Then wait |
|---|---|---|
| 1 | clear bit 1 of `CPU_SR` (`0x0018`) if the handler is not ready; clear bit 15 of `PIC_IE` (`0x4800`) | |
| 2 | set bit 31 of `CLK_CON1` (`0x884c`) | |
| 3 | `USBPHY_CON` (`0x9840`): set bit 16 | 1 ms |
| 4 | `USBPHY_CON` = (old & `fc0df3ff`) \| `0x1080` | 1 ms |
| 5 | `USBPHY_CON`: set bit 6 | 10 ms |
| 6 | `USBPHY_CON`: set bit 0 | 1 ms |
| 7 | `USBPHY_CON`: set bit 2 | 1 ms |
| 8 | `USBPHY_30` (`0x9870`) bits 31:30 = 2 | |
| 9 | `CLK_CON2` (`0x8850`): set bits 25:24, clear bit 27 | |
| 10 | clear bit 0 of `CLK_GAT1` (`0x8844`) (the clock gate); clear bit 6 of `USB0_POWER` (`0xa004`) | 100 ms |
| 11 | clear bit 0 of `USB1_40` (`0xd840`); `USB1_04` (`0xd804`) = `1f` | until bit 3 of `USB1_04` is set, 1 s at most |
| 12 | `USB1_00` (`0xd800`) = `f0`; `USB1_08` (`0xd808`) = 0; set bits 12:11 of `USB1_0C` (`0xd80c`) | |
| 13 | `USBEP_ADR0` (`0x984c`) = `0x8000` | |
| 14 | the core: `USB0_INTRTXE` (`0xa018`) = 1, `USB0_INTRRXE` (`0xa020`) = 0, `USB0_INTRUSBE` (`0xa02c`) = 7; then `USB0_POWER` = `0x60`: the computer sees the device | |

### Example

The 14 steps, for a program that polls. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros. What comes after them, the requests of endpoint 0, is a program of its own and is not shown.

```
    clrb    CPU_SR, CPU_SR_IE50             # 1
    clrb    PIC_IE, PIC_IE_USB0
    setb    CLK_CON1, CLK_CON1_USB          # 2
    setb    USBPHY_CON, 0x10000             # 3
    wait    1
    field   USBPHY_CON, ~0xfc0df3ff, 0x1080 # 4: (old & fc0df3ff) | 0x1080
    wait    1
    setb    USBPHY_CON, 0x40                # 5
    wait    10
    setb    USBPHY_CON, 1                   # 6
    wait    1
    setb    USBPHY_CON, 4                   # 7
    wait    1
    field   USBPHY_30, 0xc0000000, 0x80000000 # 8: bits 31:30 = 2
    setb    CLK_CON2, CLK_CON2_USB          # 9
    clrb    CLK_CON2, CLK_CON2_USB27
    clrb    CLK_GAT1, CLK_GAT1_USB          # 10: the clock gate
    clrb    USB0_POWER, USB0_POWER_SOFTCONN
    wait    100
    clrb    USB1_40, 1                      # 11
    wr      USB1_04, 0x1f
    l.addi  r5, r0, 1000                    #     until bit 3 of USB1_04, 1 s at most
1:  wait    1
    l.mfspr r3, r0, USB1_04
    l.andi  r3, r3, 8
    l.sfnei r3, 0
    l.bf    2f
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    1b
2:  wr      USB1_00, 0xf0                   # 12
    wr      USB1_08, 0
    setb    USB1_0C, 0x1800
    wr      USBEP_ADR0, 0x8000              # 13
    wr      USB0_INTRTXE, 1                 # 14: INTRTXE, INTRRXE, INTRUSBE
    wr      USB0_INTRRXE, 0
    wr      USB0_INTRUSBE, 7
    wr      USB0_POWER, USB0_POWER_HSEN | USB0_POWER_SOFTCONN #     POWER: the computer sees the device
#   from here on read USB0_INTRUSB, USB0_INTRTX and USB0_INTRRX again and again
```

Run in an emulator of this camera, with its model of a computer on the cable: the 14 steps went
through without a complaint, bit 3 of `USB1_04` (`0xd804`) came at the first look, and after the
last write the model's computer reset the bus (bit 2 of `USB0_INTRUSB` (`0xa028`)) and
sent its first request to endpoint 0 (bit 0 of `USB0_INTRTX` (`0xa008`), bit 0 of `CSR0`, 8 in
`USB0_RXCOUNT` (`0xa060`), and at `0x8000` the bytes `80 06 00 01 00 00 12 00`, which ask for the
device's description). The emulator's controller is its author's guess.
**Run on the camera**, on a Mac: the 14 steps went through, bit 3 of `USB1_04` came at the first
look, then the bus reset and a request of 8 bytes. That computer's first was `00 05 01 00 00 00 00
00`, the device's new address, not the description: be ready for either.

The ROM also sets bit 8 of `USBPHY_CON` (`0x9840`) after step 7 when bit 0 of the third [factory word](clocks-power.md#factory-words) (probably eFuse) is 1. What the bits of `USBPHY_CON` are is not known; another order with other values exists
(F, from `0x21307400`) and was not tried. To let go of the bus: clear bit 6 of `USB0_POWER` (`0xa004`); for good, also bits 0, 2, 18, 19 of `USBPHY_CON`.

## Speed

What limits a program that sends is the CPU's copy: 8 us for 512 bytes from the cache, 16 us from RAM (M).

Three functions at once work: a disk on endpoint 1 (both ways), a webcam's pictures on endpoint 2 (bulk) and its sound on endpoint 4 (isochronous), in one configuration of five interfaces. Polled, with a Mac reading 2.0 MB/s from the disk (3.1 alone),
640 x 480 pictures went on at 14 to 18 a second (16 to 20 without the disk), the bytes read all right (M).

## The other controller

`0xd800`–`0xd850`: the ROM has a second set of USB routines (`0x105c68`, line 29) for a controller with a command register (`USB1_10`, `0xd810`) in place of the MUSB's. The loader starts and watches both: it serves the first when bits 31:30 of `USBPHY_CON` (`0x9840`) are 0, the second when bits 9:8 of `USB1_00` (`0xd800`) are (`0x1038cc`, F). Whether this camera's connector is on the second, or on nothing, is not known.
`0xd840`–`0xd850` copy a packet between two addresses: control, address, address, length less one, and bit 0 of `USB1_44` (`0xd844`) when done (F, not tried).

## Traps

- Endpoint 1's two directions share buffers. A wait for its sending to finish may never end if the computer's next request is already there (O).
- Change of the CPU's clock with USB up: see [clocks-power.md](clocks-power.md#pll1-the-cpus-clock).
- The answer to "set address" counts only after the status stage: write `USB0_FADDR` (`0xa000`) then (G, M).

**Sources.** [The core compared with the MUSB's manual on another camera](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md), by [matu6968](https://github.com/matu6968/appotech-sdk).
