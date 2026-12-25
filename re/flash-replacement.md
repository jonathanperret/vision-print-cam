# Replacing the stock firmware in the flash

Study and rehearsal, 2026-12-24. **Nothing has been written to any camera's flash by this work, and it used no camera.**
Addresses `10xxxx` are in `dumps/bootrom.bin`, `0x02xxxxxx` in the stock application, "flash x" is an offset in `dumps/stock-flash.bin`.

## What the BootROM does at power-on

Read in `dumps/bootrom.bin`. **Its first 1 KiB reads as zeros** (published dump, and the camera through the loader), and the reset code
is there: **which source it tries first, and what it does when all fail, cannot be read.** What can:

**The header** (routine `0x00100478`, the same for flash and card):
- reads sector 0. If it begins with an x86 jump (`EB xx` or `E9 xx`, a FAT boot sector), the header is looked for further in;
- wants `02 00` at +2, `BLDR` at +4, `55 AA` at byte 510 (or at +14);
- flag byte +10 (ours `05`): bit 2 clear = the sum of the 512 bytes must be 0; bit 7 = the program is stored scrambled; bit 1 = the third part of its key is in the header
  ([bootrom-hidden.md](bootrom-hidden.md), "How a scrambled program starts"); bit 0 = run the code at +0x4c first;
- +0x20 load address (`0x02000000`), +0x24 first sector (17), +0x28 sector count (994), of 512 bytes. No limit on the count is checked;
- +0x30: a CRC-16 of the loaded data is compared with it, but a mismatch is **ignored** when the header gives its own read settings at
  +0x38, as the stock one does (byte `ctx+21`, `0x001006e8..0x00100708`; the stock value `4567` is a placeholder). So **the ROM does
  not check our program**. Agrees with patched applications that started on this ROM (another 211646, Julien Dorra's; other cameras);
- if sector 0 is not a header but ends in `55 AA`, it is taken as a partition table and each partition's first sector is tried (`0x00100730`).

**The stock header's code** (+0x4c) reads sectors 1..16 (the 8 KiB "bootstrap") into on-chip RAM and calls `0x1238` there, which sets up
the RAM chip. Then the ROM copies the program to RAM and calls the bootstrap, which sets the clock (144 MHz), its stack at the top of
RAM and calls `0x02000418`.

**Sources** (a table at `0x00106230`, read by the hidden code, so **their order is inferred**): the USB loader `0x0010385c`, the **SD card**
`0x00103834`, the flash on other pins `0x001037f8`, the flash `0x001037bc`, then several serial ports. The card routine uses the pins of
this camera's card slot (bank A 0..2, `0x8344` bit 16) and the same header.

**A bad or blank flash.** On other cameras with this same ROM, shorting the flash's data lines while plugging USB in brought up the USB
loader `1908:3319` by itself (`re/soc/spi-boot-recovery.md`, `re/soc/silvergear/`): **so an unreadable header ends in the loader** (proven on
hardware, not on a 211646, and with a short, not a blank chip). A **valid header over a broken program** does not: the ROM starts it, every time.
