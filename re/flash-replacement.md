# Replacing the stock firmware in the flash

Study and rehearsal, 2026-12-24. **Nothing has been written to any camera's flash by this work, and it used no camera.**
Addresses `10xxxx` are in `dumps/bootrom.bin`, `0x02xxxxxx` in the stock application, "flash x" is an offset in `dumps/stock-flash.bin`.

## Verdict

**It can be done, and the whole of it starts in the emulator. It is not ready to be done on the camera.** A full 2 MiB image
(`tools/flash_image.py`) starts our starter and then the camera app from the BootROM on, with RAM full of noise. One 211646 (flash
`856015`) has taken the same kind of change and started from its flash (below).

Missing before any write:
1. **A program that writes the flash from RAM**, with read-back, and the owner's yes to it. There is none that can reach the camera, on purpose.
2. **The cold start** on the real chip (`re/cold-start.md`, another study): the emulator only assumes what a chip is at power-on.
3. The tests below that write nothing.

### Open risks

| Risk | What is known | How to settle it |
|---|---|---|
| Our starter does not start cold on the real camera: **no way back without opening it** once the switch is made | Emulator only. Julien Dorra's starter did start on an `856015` camera | Test 2 below, if the ROM tries the card first |
| The ROM does not go to its USB loader when the flash has no valid header | Read from the readable ROM code; seen on **other** cameras with this ROM, with the flash's data lines shorted; never on a 211646 | **No test writes nothing and keeps the case closed** |
| A power cut during the four-byte jump leaves a word that is neither old nor new | About 2 ms at most. Sample values in the table below | Keep power steady (USB and battery); the writer checks and writes again while it still runs |
| Our flash chip (`5e4015`) and programming a page that is already programmed | Its datasheet asks for erased bytes (below). Done once on the other chip | Unverified; a read-back catches a failure while power is on |
| Restoring stock | Never tried on hardware by anyone we know of | Rehearsed in the emulator only |
| A broken program with a valid header starts every time | The ROM checks nothing of the program | Our starter checks the program's CRC and goes to the loader; BACK does too |

## The layout

Nothing of the stock flash changes but what is listed. Two ways into the starter were built and tried; **`jump` is the default**.

| | `jump` | `header` |
|---|---|---|
| Starter | flash `0x52618` (stock code a power-on does not run) | flash `0x0c0000` (stock assets a power-on does not read) |
| Switch | flash `0x2618`: `FC 4F E1 D7` to `00 40 01 00` (`l.j 0x02050418`), bits only cleared | sector 0: first sector +0x24 = `0x600`, count +0x28 |
| Program | a `build/NAME.elf` at flash `0x100000`, up to `0x1f8000` | the same |
| Stock settings | `0x1f8000..` untouched | the same |

The starter (`rust-sdk/flashboot`, 34 KB, the same bytes in both; it never writes the flash) is entered by the stock bootstrap, copies itself
to `0x02380000`, keeps the camera's supply on, opens a **300 ms window for BACK** once POWER is let go (waiting for that 2 s at most: POWER
hides every other key), then loads the program, checks its CRC and enters it with `r7 = 'SPIB'`. On BACK or anything wrong it goes to the
BootROM's USB loader. First picture of the camera app in the emulator: about 1.3 s after power-on.

Ways back, from the one that needs least to work:

| Way back | Needs | Proven |
|---|---|---|
| The card (BootROM's card routine) | the ROM trying the card before or after the flash | **unknown** (hidden code) |
| The ROM's loader, no valid header in flash | that fallback | read in the ROM, seen on sibling cameras |
| Hold BACK while plugging USB or pressing the reset hole, or hold BACK and press POWER | bootstrap, starter | emulator |
| A broken or absent program | bootstrap, starter | emulator |
| From the running app (`tools/ramlaunch.py`) | the app | the loader path runs on the camera from RAM |

Without a computer on USB the loader waits with a black screen until the reset hole or power is cut.

## Writing, restoring, and where it can stop

`python3 tools/flash_image.py plan IMAGE` (and `--restore`) lists the writes; `cuts` makes the flash as each interrupted write could leave
it (erases half done or with random bits risen; programs half done or with random bits fallen), and each was started in the emulator.

**Putting it on (`jump`)**: 1. the starter, 9 sectors (stock still starts: a power-on does not run them). 2. read back. 3. **the four bytes
at `0x2618`**, no erase. 4. read back. 5. the program (from here the starter runs, and sends to the loader until the program is whole).

**Bringing stock back**: sector `0x2000` must be erased (bits must be set again), and it holds the end of the bootstrap. Order, the stock
updater's (`re/stock-updater.md` 1.4, 1.5): 1. **zero `BLDR`** at +4 (only clears bits). 2. erase and write back every other sector,
`0x2000` included; read back. 3. erase sector 0, write it, `BLDR` last. From step 1 to the last write there is no header: **everything rests
on the ROM's loader**, for as long as the writing takes (about 2750 writes). A stock mode without any erase is possible and not built: the
starter could put the stock application itself into RAM (the four bytes and its own 9 sectors taken from a copy) and enter it.

### The switch compared

| | `jump` (four bytes) | `header` (as the stock updater: header out first, in last) |
|---|---|---|
| Stock changed | 9 sectors of code and one word | 9 sectors of assets; the code untouched |
| What a cut in the switch leaves | a word between the old and the new: stock, our starter, or neither | no header: the loader **if the fallback works**, else nothing |
| How long it takes | one program, 2 ms at most | one erase and about 18 programs: 50 to 350 ms |
| Flash operation | programs an already programmed word | ordinary erase and program |
| Restore | many sectors, needs the fallback | 9 asset sectors (stock runs without them) and sector 0; needs the fallback |

**Both can zero `BLDR` without an erase.** The readable routine (`0x00100478`) accepts only `02 00` at +2 with `BLDR` at +4 and `55 AA`:
with `BLDR` zeroed first and written back last, a half-written sector 0 cannot show it except when its last write is complete. The
partition-table path (`0x00100730`) finds no other `BLDR` in the flash.

**Recommendation: `jump` to install**, because stock keeps starting until one short write, and nothing has shown that the ROM falls back
here; the `header` order for restoring and anything else that erases the bootstrap. What speaks for `header` instead: it uses only
operations the datasheet describes, and if the fallback works no cut can lose the camera. **The owner's choice.**

### The flash chips and a second program

- **ZB25VQ16** (`5e4015`, ours; Zbit datasheet, lcsc.com C495746): §7.2.1, Page Program writes "at previously erased to all 1s (FFh) memory
  locations"; §6.5, "Before this can be applied, the bytes of memory need to be erased to all 1s". **Programming our word again is outside
  what it promises.** It usually works on NOR flash: unverified for this chip. tPP 0.6 ms typical, 2 ms at most; sector erase 40 ms, 300 ms
  at most.
- **P25Q16H** (`856015`; Puya datasheet V1.7, lcsc.com C559220): §10.24 allows from one byte to a page, "without effect on other address of
  the same page", recommends "each Page being programmed only once" and refers to an application note (not read) for several programs in
  one page. Re-programming a byte is neither allowed nor forbidden.

### Cut points, run in the emulator

<!-- CUTS -->

## Julien Dorra's camera

From their public repository, which has no licence for its code (none copied, nothing run): `camera/vision211646/recovery/PERMANENT.md`
at `409d040`, and their answer on issue 1 (2026-12-24), used here with their leave, credit to them. On a real 211646 with `856015`:

1. Their first install took at the first try and their program started from the flash (without seeing the sensor).
2. The four bytes at `0x2618`, `FC 4F E1 D7` to `00 40 00 00`, programmed without erasing: worked, on their one chip, CRC checked after.
   Not tried: a power cut; a `5e4015`.
3. No failed start since. SHUTTER at start-up reaches their updater, through which they replaced one game by another.
4. The loader `1908:3319` seen only after software handed over. The fallback with damaged start-up code was never tried.
5. **Restoring stock was never tried on hardware.**
6. The one cold-start difference found: the low six bits of SPR `0x8868` must be `0x30` if bit 5 is clear; they wait 525 ms (not
   measured as a minimum; `apx` waits 50 ms).

## Why this layout

- **The BootROM** (next section) does not check the program, so a wrong one with a right header starts for ever: hence a starter that
  checks, and a key that stops before the program is read.
- **The stock bootstrap is kept**: it sets up the RAM chip, which we have not done ourselves.
- **A power-on runs little of the stock application**: with `0x52000..0x5c000` zeroed, stock starts the same (screen and counts). Its
  other modes, USB among them, were not tried: a cut during step 1 might leave a stock that starts but lacks something.
- **A power-on reads much of the flash**: `0x000000..0x080000`, `0x11e000..0x181000`, `0x190000..0x19e000`, `0x1be000..0x1c8000`,
  `0x1f8000..0x1fa000`. So the program, at `0x100000`, is written only after the switch: with it in place stock does not start.
- **The flash chips differ** (`5e4015`, `856015`); a writer must accept these two and no other.

## Tests on the camera that write nothing

To be run together, cheapest first. None writes the flash. The camera needs the owner; 1 needs the broker.

1. **The starter from RAM.** Camera on, its card unmounted: `cargo vpc run flashboot --camera --who SESSION --what "starter from RAM"`. The
   flash holds no program of ours, so it must end in the loader: USB `1908:3319`, black screen. Shows: the starter's flash reading and its
   way to the loader on this chip. Not the cold start.
2. **Does the ROM try the card first?** Make `card-test.img`: `python3 tools/flash_image.py build ANY.elf full.bin`, then
   `head -c 524288 full.bin > card-test.img`. Write it raw to a card nobody needs (`diskutil unmountDisk /dev/diskN`, then
   `sudo dd if=card-test.img of=/dev/rdiskN bs=64k`; check N twice; the card loses its files). Card in, USB plugged, switch on.
   **`1908:3319` and a black screen: the ROM boots the card** (our starter ran cold from it and found no program in the flash): a way back
   from anything, and a rehearsal of the cold start. The stock screens: it does not, or only when the flash fails; nothing learnt about
   that. In the emulator the first happens. No `DestBin.bin` is involved and the card holds no file system.
3. **The reset hole with USB plugged**, on stock: note what comes up (expected: stock starts).
4. **The flash chip's status registers** (commands `05`, `35`), for protection bits. Needs a small RAM program that does not exist.

Opening the case and shorting the flash's data line while plugging USB in would settle the fallback without a write.

## Where the owner must say yes

1. Tests 1 (RAM only) and 2 (writes a **card**).
2. Making a writer for the camera at all.
3. `jump` or `header`.
4. Each write session: the first install; later changes of the program; restoring stock.

## What the BootROM does at power-on

Read in `dumps/bootrom.bin`. **Its first 1 KiB reads as zeros** (published dump, and the camera through the loader), and the reset code
is there: **which source it tries first, and what it does when all fail, cannot be read.** What can:

**The header** (routine `0x00100478`, the same for flash and card):
- reads sector 0. If it begins with an x86 jump (`EB xx` or `E9 xx`, a FAT boot sector), the header is looked for further in;
- wants `02 00` at +2, `BLDR` at +4, `55 AA` at byte 510 (or at +14);
- flag byte +10 (ours `05`): bit 2 clear = the sum of the 512 bytes must be 0; bit 1 = a scrambling key; bit 0 = run the code at +0x4c first;
- +0x20 load address (`0x02000000`), +0x24 first sector (17), +0x28 sector count (994), of 512 bytes. No limit on the count is checked;
- +0x30: a CRC-16 of the loaded data is compared with it, but a mismatch is **ignored** when the header gives its own read settings at
  +0x38, as the stock one does (byte `ctx+21`, `0x001006e8..0x00100708`; the stock value `4567` is a placeholder). So **the ROM does
  not check our program**;
- if sector 0 is not a header but ends in `55 AA`, it is taken as a partition table and each partition's first sector is tried (`0x00100730`).

**The stock header's code** (+0x4c) reads sectors 1..16 (the 8 KiB "bootstrap") into on-chip RAM and calls `0x1238` there, which sets up
the RAM chip. Then the ROM copies the program to RAM and calls the bootstrap, which sets the clock (144 MHz), its stack at the top of
RAM and calls `0x02000418`.

**Sources** (a table at `0x00106230`, read by the hidden code, so **their order is inferred**): the USB loader `0x0010385c`, the **SD card**
`0x00103834`, the flash on other pins `0x001037f8`, the flash `0x001037bc`, then several serial ports. The card routine uses the pins of
this camera's card slot (bank A 0..2, `0x8344` bit 16) and the same header; in the emulator it starts the stock image from a raw card.

**A bad or blank flash.** On other cameras with this same ROM, shorting the flash's data lines while plugging USB in brought up the USB
loader `1908:3319` by itself (`re/soc/spi-boot-recovery.md`, `re/soc/silvergear/`): **so an unreadable header ends in the loader** (proven on
hardware, not on a 211646, and with a short, not a blank chip).

## The emulator, and what it does not show

`vpcemu --flash IMAGE --sram-noise --guard-boot` starts in the ROM's flash routine (`0x001037bc`), not at reset; calls into the hidden
1 KiB return at once. SRAM and the RAM chip hold noise. Invented: the sensors, printer, card and key ladder models, and what the clock,
the power chip and the RAM controller are before a program touches them. It does not restart after a watchdog reset.
