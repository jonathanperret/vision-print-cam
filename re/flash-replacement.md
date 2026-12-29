# Replacing the stock firmware in the flash

Addresses `10xxxx` are in `dumps/bootrom.bin`, `0x02xxxxxx` in the stock application, "flash x" is an offset in
`dumps/stock-flash.bin`.

## Where it stands

**Three 211646, all with the flash chip `5e4015`, start our camera application from their flash**, each written on the owner's yes.
`tools/flash_image.py` makes the image and lists its writes, `rust-sdk/flashboot` is the starter, `rust-sdk/flashwrite` the installer, which
installs over the stock firmware in one run and updates, and the restorer, which puts the stock flash back.

| | On a camera |
|---|---|
| A start from the flash: POWER held, a short tap, the cable alone | seen on two cameras; on the third, started by keys over USB |
| BACK held while the cable goes in: the BootROM's USB loader, which stays | seen on two cameras |
| The chooser, with the starter's first copy | at every start |
| The chooser, with the second copy: the BootROM's reading of it at that moment | **not seen**: emulator. A first install relies on it from the jump to the end of the first copy |
| The first install over the stock firmware, in one run | **not run**: emulator. The three cameras got the same sectors in another order, by way of an earlier arrangement (below) |
| An update of the program; of the starter, both copies | done, several times: every sector read back, and the new program started from the flash |
| An install or an update that is stopped | **not seen**: emulator |
| The restorer | **not run**: emulator |
| `cargo vpc launch` from the application in the flash | works |

## The layout

| Flash | What |
|---|---|
| `0x000000..0x003000` | The stock header, bootstrap and entry, but for two words: at `0x28` the number of sectors the BootROM loads, 994 to 226 (`e2 03` to `e2 00`); at `0x2618`, the first instruction of the stock application, `l.j` to `0x12618` (`FC 4F E1 D7` to `00 40 00 00`). Both are made by clearing bits |
| `0x003000..0x01e000` | The starter: what is copied to `0x02380000`, in `0x3000..0x12000` and `0x13000..0x1e000`. Its record is its last 16 bytes: `VPCS`, its length, the sum of its words, the sum of all the sums on the way |
| `0x012000..0x013000` | In the middle of it: the first instructions, at `0x12618`, and the chooser, at `0x126e4` |
| `0x01e000..0x039000` | The same 27 sectors once more |
| `0x0e3000..0x1f8000` | The program, its file as it is, 1,134,592 bytes at most |
| `0x1f8000..0x1fa000` | The stock firmware's settings and its album's index, untouched |
| `0x1fa000..0x1fc000` | Our settings and the keys' calibration, below. Blank in the stock flash |
| the rest | What was there, unused |

- **The BootROM** loads the 113 KB from `0x2200` on, which hold the starter's first copy, and the stock bootstrap enters them at the jump.
- **The chooser** (`flashboot/src/chooser.rs`) copies the starter to `0x02380000` and enters it if its record is right. If not, it has the BootROM (`0x101484`) read the second copy over
  the first in the RAM, and looks again. It takes about 10 ms. With both copies damaged it goes round for ever, and BACK does nothing then, since the starter is what looks at the keys.
- **Sector `0x12000` is written once**, by the first install, and the installer refuses a flash where it is another one. Its first instructions copy 74 KB of the first copy to `0x02380000`, which is of
  no use since the chooser does it again: they are those of a starter that had no chooser, kept so that every camera has the same sector.
- **The starter** reads the program at 18 MHz while the screen starts, and once more at 6 MHz if the checksum is wrong. 18 MHz has been tried on
  the cameras with chip `5e4015` only; blocks of 32 KB as the starter asks for, 20 readings of 327 KB without a wrong byte.
- **How it starts** (`flashboot/src/main.rs`, `Start`): POWER still held when it looks: the face, and the camera is on; let go before, it goes off
  and has shown nothing. The cable: the face too; **BACK held then leads to the USB loader**. The clock's alarm (the chip's bit, and an alarm that is set), or a restart of a camera that was on: no face, and no wait for POWER.
  A program that is damaged or missing: the USB loader. There is no way to the stock firmware.
- **The program finds the screen on, its variables cleared and the panel's period measured** (r8 bits 31 and 29:20, `rt::starter_shows`, `rt::starter_period`), and does none of that again; the camera application's menu opens out of the eye.

## The first install, over the stock firmware

One run of the installer, in this order, each sector read back:

1. the program;
2. the starter's second copy, `0x01e000..0x039000`;
3. sector `0x12000`, then the jump at `0x2618`;
4. the starter's first copy;
5. the program and both copies read once more, then the two bits of the header's count.

**From the first write of step 2 to the jump, nothing starts.** The stock application is `0x2200..0x7e600`, and both copies of the starter lie in it: with the second copy alone written, the stock firmware stops 0.76 s after power-on (emulator).
There is no room for a starter, its copy and its sector of first instructions that the stock firmware does without. Without power in that moment (the cable and the battery both), the camera has to be opened: short the flash's
data line while plugging USB in, so that the BootROM goes to its loader (seen on sibling cameras, never on a 211646), and run the installer again from there.
The owner accepted this (2026-12-29), in place of an install in two stages.

- **How long**: 28 sectors. In the emulator 3.1 s with a sector erase of 60 ms. On the cameras a sector took 0.09 s (264 in 23.0 s, read back): about 2.5 s, **not measured as such**.
- **The jump is made as early as can be**: with the second copy and sector `0x12000` in, the chooser finds the first copy wrong and takes the second (emulator; not seen on a camera, table above).
  The jump is one program of four bytes, 30 µs on the chip: a value between the two words is neither firmware.
- **What guards it**: the installer does not start without USB power and a battery at 2 of 5 or more; it holds the USB link, and POWER does not leave it while it writes. A sector that reads back wrong is
  written again, and a run that fails says "NOT WHOLE: run this again before switching off": `cargo vpc launch` reaches it while it has power.
- **Before step 2, the stock firmware still starts** (emulator: as before, up to its look at the card at 3.4 s), over the program too, though it reads pictures from there
  ("Why this layout"). From the jump on, the camera starts ours: stopped in step 4, the new program runs, and the installer run again does the rest as an update.
- **In the emulator** (`flashwrite/run_emu_checks.sh`, `flashboot/run_emu_checks.sh`): the flash after the run is the image byte for byte; stopped in the program, in the moment when nothing starts and after the jump,
  and run again, the same; the flash as each of 18 points up to the end of the program and from the jump on leave it starts, the stock firmware or ours.

**The other way that was looked at: the header out first**, as the restorer does. In the emulator the BootROM then goes to its USB loader ("What the BootROM does at power-on"), so an install that is stopped
could be run again. It has never been seen on a camera, the installer would erase sector 0, and on its way the BootROM pulls PA9 up.

## An update

Over an install the installer writes the program, then the second copy of the starter, then the first, and never sector `0x12000`. **Only one copy is ever being written, and only while the other is whole**: if it
finds the first damaged, it first makes it whole from the second. Stopped anywhere, the camera starts; but in the program, the starter finds it damaged and goes to the USB loader, screen dark, from where the installer
can be run again. Sectors that are the same already are not written: with the same starter, the program alone.

    cargo vpc build flashboot camera-app
    python3 tools/flash_image.py --starter rust-sdk/flashboot/installed/flashboot.elf build rust-sdk/camera-app/build/camera.elf new.bin
    python3 tools/flash_image.py payload new.bin payload
    FLASH_PAYLOAD=$PWD/payload cargo vpc build installer          # rust-sdk/flashwrite/build/installer.elf

`--starter` names the starter that the cameras have, so that it is not written. Without it the starter is the one just built, which replaces theirs: `installed/flashboot.elf` is then to be replaced by that build.
The installer is started over USB (`cargo vpc launch`), or from the camera application's own list (`APPS/installer.elf`, cable in). It reads the flash twice, says what it will write, and writes nothing before SHUTTER;
BACK leaves. "DONE, all read back", then POWER held 1 s leaves it for the program in the flash.

In the emulator: the flash after an update is the image byte for byte; stopped at three points and run again, the same; started from the application's list; the flash as each of 13 points where a change of the starter
can stop leaves it starts; a first copy that another installer left damaged is made whole first.

## The installer and the restorer

One body of writing code (`flashwrite/src/spi.rs`): what each may change is data (`guard.rs`), checked in the lowest function; no chip or block erase, no status
write. Both check chip, status, their own way of addressing against the driver's, USB power and battery level, and read the flash twice.
Nothing is written before SHUTTER.

**The installer** takes the first three sectors for stock ones but for the two words, each of which must be a value that clearing bits leads through. With our jump, sector `0x12000` must be ours: an update. With any
value from the stock jump to ours: a first install. Anything else is refused, and nothing is written.

**The restorer** has the stock flash below `0x1f8000` in it, checked against the dump's checksum. `BLDR` in the header is zeroed first; then every sector that differs; sector 0 last, with `BLDR` at its very end.
From its first step to its last there is no header: **everything rests on the BootROM's loader**, which a flash without a header leads to in the emulator and has not been seen to on a camera. The routine that
looks for a header (`0x00100478`) accepts only `02 00` at +2 with `BLDR` at +4 and `55 AA`, so a half-written sector 0 cannot show one before its last write, and the partition-table path
(`0x00100730`) finds no other `BLDR` in the flash. In the emulator it puts the stock flash back byte for byte. Built programs that write the flash are not kept in Git, nor published.

`python3 tools/flash_image.py plan OLD.bin NEW.bin` lists the writes; `cuts` makes the flash as each interrupted write could leave
it (erases half done or with random bits risen; programs half done or with random bits fallen).

## What was seen on the cameras

- **The flash write test** on chip `5e4015`, before the first install: 16 pages, no wrong or unstable bit; four bytes programmed over without an erase in
  30 µs at most, a page in 152 to 183 µs, a sector erase in 31 ms, the rest of the flash unchanged.
- **The starter from the RAM** (`flashboot/rehearsal.py`, nothing written): entered with the stack in the RAM chip and the BootROM's stack page at `0x1e6c` as the stock bootstrap leaves them, and given a program that is
  none, it went to the USB loader, which came up as a new connection, was still there 47 s later, took another program and started it. BACK held by a finger (511 on the ladder), with a good program: the screen stayed black and
  the loader was on USB, still there 40 s later. With no key it draws its pictures and enters the program. Not from the RAM: the BootROM's reading of the second copy.
- **From real plug-ins and power-ons**, on two cameras: BACK held while the cable went in led to the loader, which stayed for the 16 s it was watched; POWER held: the face, then the menu out of its eye; a short tap: nothing, and the camera stays off;
  the cable alone: the face, then the menu. POWER held 0.65 s does not turn the camera off, 0.85 s does (keys over USB).
- **The writes**: on all three, the program, both copies of the starter, sector `0x12000`, the jump and the count, every sector read back; 54 sectors of the starter and some 200 of the program in 19.4 to 23.0 s,
  the program alone in 18.5 to 19.2 s. Several updates on one camera, each started from the flash after it.
- **The third camera** (2026-12-29): BootROM as the published one, flash as `dumps/stock-flash.bin` but for 6 bytes of the settings and the album's index (`0x1f8000`, `0x1f9000`), before its install.

## An earlier arrangement

The cameras were first written another way, and one still has it: a smaller starter at flash `0x52618`, in stock code that a power-on does not run, the jump `00 40 01 00` to it, and the program deflated at `0x083000`,
in the stock photo frames; the rest of the stock firmware whole. There **M held at power-on gives the stock firmware**, if POWER is let go early (seen on the camera), and that starter's own way to the USB loader, BACK included,
very likely fails (`cold-start.md`: the loader's stack). The installer takes such a flash for a first install, its jump being between the stock one and ours; nothing that its start needs is written before the jump. In the emulator, once: the flash
after it is the image byte for byte.

## A start, beside the stock firmware's

Emulator, from power-on with POWER held (its first half second is not the camera's; the films below say to add about 0.65 s to all of them):

| | Stock | Ours |
|---|---|---|
| Something on the screen | 1.70 s | 0.48 s |
| Sound | 1.80 to 3.42 s | 0.48 to 1.02 s |
| The menu is whole | 3.8 s | 1.38 s |

**Filmed on the camera, 2026-12-26**, from the click of POWER, at 240 frames per second (one start each), with an earlier starter that waited longer before it lit the screen:

| | The BootROM loads 497 KB | 113 KB |
|---|---|---|
| The blue light comes on | 0.36 s | 0.36 s |
| It goes off | 0.89 s | 0.87 s |
| The screen lights | 1.15 s | 1.13 s |

The light is PA7, the UART's output: the stock bootstrap turns it on with its first writes (`0x127c`, [bootstrap.md](bootstrap.md)), the starter takes the pin back (F, and a trace of the emulator).
**The shorter load gained about 0.02 s, not the 0.52 s of the emulator**, whose CPU clock at power-on (96 MHz) is invented.

**The sound** (`splash::chime`) is started by the starter with the first picture, at the volume that the settings in the flash have. The speaker's DMA then plays it alone, from `0x023e0020`, while the
application starts, which takes it over (`audio::leave_playing`, `take_over`; r8 bit 30). The menu is whole at 1.38 s with it and without it. No sound at volume 0, at a start by the alarm, or
when a program is left. Without settings in the flash the application plays it, at 1.04 s. That the sound goes on without a click while the application sets its clocks is not known: the emulator does not tell.

**SHUTTER held at the start opens the Photo page**, without a photo being taken. POWER hides every other key, so it has to be let go first: before the application looks (0.99 s), the
face gives way to the Photo page; later, to the menu and then the page. The starter takes SHUTTER for a finger on POWER, else it would switch off.

**What the half second with the blue light is made of** can be read at the next real start from the flash. The bootstrap's oscillator check sets timer 0's count (`0x9804`, 32768 a second) to 0 in each of its
rounds and leaves it running; the starter reads it before anything else (`rt::timer_at_entry`), and the application logs it: "the starter found timer 0 at ...". That is the time from the start of the
last round to the starter: the end of that round, the RAM chip's start, the load and the chooser. In the emulator 5529, 168.7 ms, as its trace of the registers has it. The count goes round after half a second. Not from the RAM:
there the bootstrap has not just run. The emulator has this part wrong: its load of 113 KB takes 155 ms, but on the camera 384 KB less gained 0.02 s; and the check's rounds, at an invented 96 MHz, take 58 ms
(20 rounds are at most 0.37 s at any clock, since a round of more than 600 counts is the last).

**Measured on the camera, 2026-12-26**, from the RAM, one run each ([boot-timing](boot-timing/steps.s): the BootROM's own search and load, 0x100478, given a read routine that notes timers 1 and 2; it ends in the BootROM's
reset). Off the PLL as the ROM's start does it (`0x8850` bit 0, then `0x8848` bits 1:0 cleared) the CPU runs at **2.39 MHz**: timer 2, on the CPU's clock / 128, against the 32768 Hz oscillator; the same
timer gives 144.0 MHz on PLL1.

| Step | Camera | Emulator |
|---|---|---|
| The header, 1 sector | 18 ms | 0.1 ms |
| The bootstrap, 16 sectors, at the slow clock | **330 ms** | 11 ms |
| The bootstrap: oscillator check (one round, 117 ms) and RAM chip | 122 ms | 40 to 60 ms |
| The program, 226 sectors | 77 ms | 154 ms |
| 994 sectors | 340 ms | 679 ms |

The first two make the 0.36 s before the blue light. The ROM reads twice as fast as one line at 6 MHz would. The flash's divider, header byte `0x40` ([dividers.s](boot-timing/dividers.s)), CRC of what came:
5 as now, 9 sectors slow 187 ms, 226 fast 77 ms; **1, 63 and 26 ms, the same CRCs**; 0, 32 and 13 ms, **wrong CRCs** both times. From 5 to 1 is one bit cleared.

**Where the other quarter of a second with the blue light went: our own start waited for bit 5 of timer 0's control.** Filmed on 2026-12-27 beside a millisecond counter, seven power-ons from the flash: light on
for 0.505 to 0.510 s, then 0.255 to 0.272 s to the screen. The steps above give some 0.25 s for the light, and the films before and after the change from 994 to 226 sectors have the same length, so something ends
at a set time after the power-on, whatever was loaded. `clock::start` wrote `721` to `0x9800` until it read back. On a camera that is running ([control.s](boot-timing/control.s), from the RAM) the control reads
`721` straight after the bootstrap's own writes of `700` and `701`: **bit 5 does not follow what is written, it is the chip's** (M). That it comes up late after a power-on is **inferred**: no program has looked at it
then. The counter counts at the right rate without it (a ring that an earlier starter drew for 0.73 s took that long). `clock::start` now takes `701` as well. The emulator holds the bit back for 0.48 s after a
power-on, a length chosen to fit the film. Clearing bit 24 of `0x8848` for a second does not stop the crystal, so a cold one
cannot be had from the RAM.
**Confirmed from the flash, 2026-12-27**: at the first
power-on the starter found the control at `701`, bit 5 still 0, with the count at 9860 (300 ms). Filmed, four starts: light on for 0.313 to 0.322 s, screen 0.242 to 0.250 s later; from the light to the screen
0.564 s, where it was 0.76 to 0.78 s. POWER let go 0.08 to 0.32 s after the light came on, four times: the camera went off and showed nothing.

## The settings in the flash

`jt5295/src/saved.rs` reads, `camera-app/src/saved.rs` writes, the only code in a program for daily use that can. A record of 1 KB holds the texts of `/CAMERA.CFG` and `/KEYS.CFG`, a number and a
check; eight places are used in turn, and the newest that is whole counts. A sector is erased only when the last record is in the other. So a save that is cut short leaves the settings of before
(emulator: a record cut short, a sector half erased).

- **Only with our starter**: the application looks at the jump at `0x2618`, which must be ours. In any other camera the settings stay on the card and the flash is not written, since the stock firmware may keep
  photos there (`0x1f9000` is its album's index).
- What the flash has counts before what a card has. At the first start with a card, the application copies the card's two files into it; the files stay, unused.
- The other programs find the volume and the calibration there too (`apx::volume`, `apx::multikeys`).
- The stock firmware keeps its settings at `0x1f8000`. A calibration of the keys has not been found in it: it has a table with a tolerance of 29 (`0x02078894`).

## The card start

`tools/cardboot.py` puts our header above the card's own partition table in sector 0, the stock bootstrap in 1..16 and a program after it,
all before the first partition, saves what was there and puts it back. In the emulator (the ROM's card routine called directly) it starts,
and stock still mounts the card. On the camera it did not start, after a watchdog restart and after a real power off and on (sectors 0 to 1327 of the card, read back): the BootROM
tries the card only when the flash has no header (below). So the card is not a way back in.

## The flash chips, and programming a word twice

- **ZB25VQ16** (`5e4015`, ours; Zbit datasheet, lcsc.com C495746): §7.2.1, Page Program writes "at previously erased to all 1s (FFh) memory
  locations"; §6.5, "Before this can be applied, the bytes of memory need to be erased to all 1s". **Programming our word again is outside
  what it promises.** It worked on our cameras (the flash write test, and the two words of every install). tPP 0.6 ms typical, 2 ms at most; sector erase 40 ms, 300 ms
  at most.
- **P25Q16H** (`856015`; Puya datasheet V1.7, lcsc.com C559220): §10.24 allows from one byte to a page, "without effect on other address of
  the same page", recommends "each Page being programmed only once" and refers to an application note (not read) for several programs in
  one page. Re-programming a byte is neither allowed nor forbidden.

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
- **The header and the bootstrap are never erased**: the two words change by clearing bits, so no write can leave a flash without a header.
- **The starter is there twice**, so that it can be replaced without a moment when nothing starts.
- **The stock firmware is not kept.** A power-on of it reads much of the flash: `0x000000..0x080000`, `0x11e000..0x181000`, `0x190000..0x19e000`, `0x1be000..0x1c8000`,
  `0x1f8000..0x1fa000`. The starter and the program lie over part of that.
- **The flash chips differ** (`5e4015`, `856015`); a writer must accept these two and no other.

## What the BootROM does at power-on

All of it is in the reference, [docs/hardware/soc/bootrom.md](../docs/hardware/soc/bootrom.md); its first KiB, which reads as zeros and holds the reset code, was got out of the camera
word by word ([bootrom-hidden.md](bootrom-hidden.md)). What matters here:

**The header** (routine `0x00100478`, the same for flash and card):
- reads sector 0. If it begins with an x86 jump (`EB xx` or `E9 xx`, a FAT boot sector), the header is looked for further in;
- wants `02 00` at +2, `BLDR` at +4, `55 AA` at byte 510 (or at +14);
- flag byte +10 (ours `05`): bit 2 clear = the sum of the 512 bytes must be 0; bit 7 = the program is stored scrambled; bit 1 = the third part of its key is in the header
  ([bootrom-hidden.md](bootrom-hidden.md), "How a scrambled program starts"); bit 0 = run the code at +0x4c first;
- +0x20 load address (`0x02000000`), +0x24 first sector (17), +0x28 sector count (994), of 512 bytes. No limit on the count is checked;
- +0x30: a CRC-16 of the loaded data is compared with it, but a mismatch is **ignored** when the header gives its own read settings at
  +0x38, as the stock one does (byte `ctx+21`, `0x001006e8..0x00100708`; the stock value `4567` is a placeholder). So **the ROM does
  not check our program**;
- if sector 0 is not a header but ends in `55 AA`, it is taken as a partition table and each partition's first sector is tried (`0x00100730`).

**The stock header's code** (+0x4c) reads sectors 1..16 (the 8 KiB "bootstrap") into on-chip RAM and calls `0x1238` there, which sets up
the RAM chip. Then the ROM copies the program to RAM and calls the bootstrap, which sets the clock (144 MHz), its stack at the top of
RAM and calls `0x02000418`.

**Sources**, in the order they are tried at power-on in this camera: the flash, the flash on other pins, the **SD card**, the USB loader; each one that finds
no header passes to the next, and the loader waits. The card routine uses the pins of this camera's card slot (bank A 0..2, `0x8344` bit 16) and the
same header; in the emulator it starts the stock image from a raw card.

**A flash without a header.** In the emulator, the stock flash with `BLDR` zeroed: the flash twice, the flash on other pins (**which pulls PA9 up, the print
head's strobe**, among its pins), the card, then the USB loader, which stays. Not seen on a camera.

**A bad or blank flash.** On other cameras with this same ROM, shorting the flash's data lines while plugging USB in brought up the USB
loader `1908:3319` by itself ([research/spi-boot-recovery.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/spi-boot-recovery.md), [research/silvergear/](https://github.com/matu6968/appotech-sdk/tree/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/silvergear)): **so an unreadable header ends in the loader** (proven on
hardware, not on a 211646, and with a short, not a blank chip).

## The emulator, and what it does not show

`vpcemu --flash IMAGE --sram-noise --guard-boot` starts in the ROM's flash routine (`0x001037bc`), not at reset; calls into the hidden
1 KiB return at once. SRAM and the RAM chip hold noise. Invented: the sensors, printer, card and key ladder models, and what the clock,
the power chip and the RAM controller are before a program touches them. It does not restart after a watchdog reset.
