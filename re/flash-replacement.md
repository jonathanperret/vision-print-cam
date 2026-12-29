# Replacing the stock firmware in the flash

2026-12-24. Addresses `10xxxx` are in `dumps/bootrom.bin`, `0x02xxxxxx` in the stock application, "flash x" is an offset in
`dumps/stock-flash.bin`.

## Where it stands

**The code in the repository makes layout 3, below, which has only been run in the emulator.** The camera at hand has layout 2 since 2026-12-26; the one given away has layout 1, which the rest of this page describes.

**Two cameras start our application from their flash**, each written on the owner's yes. First in layout 1 (`jump`, below): `23bc932089652388` on
2026-12-24 and 25 (the first camera, given away, still has it), and on the one at hand `4441dd8260715fb6` since the evening of 2026-12-25, by an update (before it `532abc7204576650`, by another).
The restorer, which puts the stock flash back, has not been used on a camera.

On the camera, 2026-12-25:
- **the update**: installer `5f86dc1311b4ba62` started from the Applications list of the application in the flash; 86 sectors in 6.7 s, all read back;
- **M at power-on gives the stock firmware, if POWER is let go early**. The starter waits 2 s at most for POWER to be let go, then looks for
  0.3 s, and POWER hides every other key: with both held until the menu, the window is missed and ours starts. From there the clip's
  launcher listed the installer: the way back below, up to starting it;
- **the USB loader from the application** (`ramlaunch.py`) came up in 1.09 s with the corrected hand-over, from the new application. Not seen yet from the small
  program of the installer, and the starter does not have the correction;
- a program that is left gives the menu back in 0.7 s, without a restart.

On the camera, 2026-12-26, from the RAM (`rehearsal.py`, nothing written): **the starter with the corrected hand-over reaches the USB loader**. Given
a program that is none, and entered with the stack in the RAM chip and the BootROM's stack page at `0x1e6c` as the stock bootstrap leaves them, it went to
the loader, which came up as a new connection, was still there 47 s later, took another program and started it: the same starter with the demo, which it unpacked and started.
**BACK held by the owner's finger** (511 on the ladder), the same day and also from the RAM, with a good program (the demo) packed: the screen stayed black and the loader was
on USB, still there 40 s later, and took another program. The same file with BACK let go before the starter ran: it started the demo.
Not covered: a real power-on or plugging in (USB and the supplies were on already). The starter without the correction was not run the same way.

On the camera before the first install:
- the flash write test passed on our chip (`5e4015`): 16 pages, no wrong or unstable bit; four bytes programmed over without an erase in
  30 us at most, a page in 152 to 183 us, a sector erase in 31 ms, the rest of the flash unchanged;
- the starter run from RAM reaches the USB loader, and from RAM starts the packed app;
- **starting from the card did not work**: a card made by `tools/cardboot.py` (sectors 0 to 1327, read back) gave the stock firmware after
  a watchdog restart and after a real power off and on. So the card is **not** a way back, whatever the ROM does with it when the flash has
  no header (not tried).

### The worst case

**Written before the first install; the starter has since run from the flash on both cameras.** If it did not run there, BACK and M do nothing (they are its
own), the reset hole only starts it again, and the card does not help. What is left is to open the camera and short the flash's data line
while plugging USB in, so that the ROM goes to its loader (seen on sibling cameras, never on a 211646), then run the restorer. Julien
Dorra's own starter did start from the flash on another 211646.

| What goes wrong | Way back |
|---|---|
| The program is bad or missing | M at power-on: the stock firmware. The starter's own way to the loader, BACK included, very likely does not work ("If an update is interrupted") |
| The running app | `tools/ramlaunch.py` from it, then the restorer |
| A failure during the install, before the switch | the installer puts the sectors back; stock still starts |
| The switch half written | the installer keeps trying and says not to switch off; the restorer can be started over USB |
| A failure during the restore, header out | the restorer keeps trying; started again, the camera waits in the ROM's loader (inferred) |

## Layout 2

| Flash | What |
|---|---|
| `0x000000..0x003000` | The stock header, bootstrap and entry, but for two words: at `0x28` the number of sectors the BootROM loads, 994 to 226 (`e2 03` to `e2 00`); at `0x2618` `l.j` to `0x12618` |
| `0x003000..0x01e000` | The starter: its first instructions at `0x12618`, what they copy to `0x02380000` in `0x3000..0x12000` and `0x13000..0x1e000` |
| `0x0e3000..0x1f8000` | The program, its file as it is, 1,134,592 bytes at most |
| `0x1f8000..` | The settings and the album, untouched |
| the rest | What was there, unused |

- **From layout 1 nothing that a start needs is erased.** The two words are changed by clearing bits: one of the jump, two of the count. Each value between leads to
  the old starter or to the new one. The header's flag bit 2 is set, so there is no sum to correct. Straight from the stock flash it is refused: the starter
  lies over code that the stock firmware runs.
- **The starter** reads the program at 18 MHz while the screen starts, and once more at 6 MHz if the checksum is wrong. 18 MHz has been tried on
  the camera with chip `5e4015` only; blocks of 32 KB as the starter asks for, 20 readings of 327 KB without a wrong byte.
- **How it starts** (`flashboot/src/main.rs`, `Start`): POWER still held when it looks: the face, and the camera is on; let go before, it goes off
  and has shown nothing. The cable: the face too; **BACK held then leads to the USB loader**. The clock's alarm (the chip's bit, and an alarm that is set), or a restart of a camera that was on: no face, and no wait for POWER.
  A program that is damaged or missing: the USB loader. There is no way to the stock firmware any more.
- **The starter in the camera is an older one**: a ring fills while POWER is held, for one second, and only then does the program start. The one above has only been run in the emulator: the menu
  whole at 1.38 s there, 2.20 s with the older one and its application.
- **The program finds the screen on, its variables cleared and the panel's period measured** (r8 bits 31 and 29:20, `rt::starter_shows`, `rt::starter_period`), and does none of that again; the camera application's menu opens out of the eye.
- **The installer** goes from 1 to 2 in two runs: program, starter, the jump; then, once BACK while plugging in has been seen to work, the count. In layout 2
  it writes the program only; stopped in the middle, the starter goes to the USB loader. It does not replace a starter of layout 2 by another; the one of layout 3 does.
- In the emulator, from power-on with POWER held: first picture at 0.5 s, the program entered at 1.5 s.
  Checked there (`flashboot/run_emu_checks.sh`, `flashwrite/run_emu_checks.sh`): each way to start; both runs, an update, each stopped at three points and run again;
  a start from the flash as it is in the middle of the first and the last sector of each part, and from every value between of the two words; stock put back byte for byte.
- On the camera, from the RAM: BACK held leads to the loader (above). Started with no key, it draws its pictures and enters
  the application (its log, read from the RAM afterwards).

**Installed on the camera at hand, 2026-12-26**, on the owner's yes for each run: installer build `1df54a87bd627471`, application `66b639891b2f18e4`, the starter kept as
`rust-sdk/flashboot/installed/flashboot-layout2.elf` (with these two files `flash_image.py` gives the installed image byte for byte, the settings and the album aside).
- First run: program, starter, jump: "DONE, all read back". Then, from real plug-ins and power-ons: BACK held while the cable went in led to the loader, which stayed; POWER held started the application.
- Second run: the count, 994 to 226: "DONE, read back". After it: BACK while plugging in, the loader on USB for the 16 s it was watched; POWER held, the face, the ring and the menu;
  a short tap, nothing, and the camera stays off; the cable alone, the face without a ring, then the menu.
- **Times on the camera**, from the click of POWER, in the owner's films at 240 frames per second (one start each):

  | | Between the two runs | After the second |
  |---|---|---|
  | The blue light comes on | 0.36 s | 0.36 s |
  | It goes off | 0.89 s | 0.87 s |
  | The screen lights | 1.15 s | 1.13 s |

  The light is PA7, the UART's output: the stock bootstrap turns it on with its first writes (`0x127c`, [bootstrap.md](bootstrap.md)), the starter takes the pin back (F, and a trace of the emulator).
  **The shorter load gained about 0.02 s, not the 0.52 s of the emulator**, whose CPU clock at power-on (96 MHz) is invented. Why so little is not known, nor what fills the half second with the
  light on. A suspect: the bootstrap's check of the 32 kHz oscillator (`0x830`), up to 20 rounds of a wait at the slow clock.
- **What a start waits for** (emulator only, so its first half second is not the camera's; this image, no card, times from power-on, from its log and a picture every 20 ms): the starter's first line at 0.28 s; the face at 0.48 s; the program is
  loaded and checked at about 0.8 s, but POWER has to be held until 1.30 s (`HOLD`); the eye's jump (`JUMP`) ends at 1.48 s; **nothing moves until 1.92 s**, while the application starts and
  looks at the card; the menu is whole at 2.20 s.

## Layout 3

Layout 2 with the starter in the flash twice, so that it can be replaced: one copy is always whole. **Emulator only.**

| Flash | What |
|---|---|
| `0x003000..0x01e000` | The starter, as in layout 2. New in it: its record in the last 16 bytes (`VPCS`, length, the sum of its words, the sum of all the sums on the way), and the chooser at `0x126e4`, in what was the blank rest of sector `0x12000` |
| `0x01e000..0x039000` | The same 27 sectors once more |
| `0x1fa000..0x1fc000` | The settings and the keys' calibration, below. Blank in the stock flash |
| the rest | As in layout 2 |

- **The chooser** (`flashboot/src/chooser.rs`) copies the starter to `0x02380000` and enters it if its record is right. If not, it has the BootROM (`0x101484`) read the second copy over
  the first in the RAM, and looks again. It takes about 10 ms. With both copies damaged it goes round for ever, and BACK does nothing then, since the starter is what looks at the keys.
- **Sector `0x12000` is never erased**, and the chooser is never replaced: the installer refuses a flash that has another one. The way to it is one of the first instructions of layout 2's starter, at
  `0x126bc`, which does nothing at power-on (`l.andi r4,r4,0xfffe`). It becomes `l.jal +40` by clearing bits, in four steps; at every value between, the starter that was there still runs.
- **The installer** works out what is there and writes in this order, reading each sector back:
  over layout 2: the program, the record of the starter that is there, the second place, the chooser, the four steps, the first place;
  over layout 3: the program, the second place, the first (if it finds the first damaged, it first makes it whole from the second);
  over layout 1: the program, the second place, the first, the jump, and in a second run the header's count.
- In the emulator: the flash after each of the three is the image byte for byte; stopped at four points and run again, the same; and the flash as each of 68 points where the writing
  can stop leaves it starts (`flashwrite/run_emu_checks.sh`, `flashboot/run_emu_checks.sh`).
- **Not seen on a camera**: the chooser, the BootROM's reading of the second copy at that moment, and an unaligned load being skipped with the caches off (two of the four steps rely on it).
  `flashboot/rehearsal.py` runs the first instructions, the chooser and the starter from the RAM, but not the reading of the second copy.

### A start, beside the stock firmware's

Emulator, from power-on with POWER held (its first half second is not the camera's; the films above say to add about 0.65 s to all of them):

| | Stock | Layout 2, as installed | Layout 3 and its application |
|---|---|---|---|
| Something on the screen | 1.70 s | 0.48 s | 0.48 s |
| Sound | 1.80 to 3.42 s | none | 0.48 to 1.02 s |
| The menu is whole | 3.8 s | 2.20 s | 1.38 s |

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
then. The counter counts at the right rate without it (the ring of the installed starter fills in the 0.73 s it should). `clock::start` now takes `701` as well. The emulator holds the bit back for 0.48 s after a
power-on, a length chosen to fit the film: the installed starter then lights the screen 0.25 s later than the new one. Clearing bit 24 of `0x8848` for a second does not stop the crystal, so a cold one
cannot be had from the RAM.
**Confirmed from the flash, 2026-12-27**, layout 3 installed (application `1a58fe3dc234309b`, installer `2ad3974ba6bfed9f`, written in 19.4 s, the starter kept as `installed/flashboot-layout3.elf`): at the first
power-on the starter found the control at `701`, bit 5 still 0, with the count at 9860 (300 ms). Filmed, four starts: light on for 0.313 to 0.322 s, screen 0.242 to 0.250 s later; from the light to the screen
0.564 s, where it was 0.76 to 0.78 s. POWER let go 0.08 to 0.32 s after the light came on, four times: the camera went off and showed nothing.
**Updated the same day**, the first update of layout 3 by itself on a camera, on the owner's yes: application `07d81b40de254e7b`, installer `6690da683376757c`, 198 sectors of the program and both places of the starter in
20.8 s, all read back; the starter is the new `installed/flashboot-layout3.elf`. POWER held 1.3 s in the installer with the cable in, then pressed again (keys over USB): the new application started from the flash.
**And once more**, on the owner's yes: application `3eb1e5da41e09689` (the chip's reset at once, the sound of turning off, main's lens start), installer `c03a9b447f504ba3`, 201 sectors of the program and both places of the starter in 21.1 s, all read back.
**2026-12-29**, on the owner's yes: application `df753bc97cbf31d8` (turning off is decided at 0.74 s; main's torch, zoom, webcam and disk at once), installer `9e28d26184d1cf34`, 201 sectors of the program alone in 18.5 s, all read back:
the starter was the same and was not written. On the camera, keys over USB: POWER held 0.65 s does not turn it off, 0.85 s does.
**The same day**, on the owner's yes: application `b55f940fe3d966df` (the New Year theme), installer `38a150339066b011`, 207 sectors of the program alone in 19.0 s, all read back. Left with POWER, keys over USB, it started from the flash with
the settings kept.
**And once more**, on the owner's yes: application `634d8a3342f1f005` (the theme's frame drawn faster), installer `2e59740360ee2539`, 209 sectors of the program alone in 19.2 s, all read back; started from the flash.
**And again**, on the owner's yes, since that one did not film after the Photo page with the theme on: application `dc9a14714a210133`, installer `ea005f2d6c80fe9d`, 210 sectors of the program alone in 19.2 s, all read back; started from the flash.

### The settings in the flash

`jt5295/src/saved.rs` reads, `camera-app/src/saved.rs` writes, the only code in a program for daily use that can. A record of 1 KB holds the texts of `/CAMERA.CFG` and `/KEYS.CFG`, a number and a
check; eight places are used in turn, and the newest that is whole counts. A sector is erased only when the last record is in the other. So a save that is cut short leaves the settings of before
(emulator: a record cut short, a sector half erased).

- **Only with our starter**: the application looks at the jump at `0x2618`, that of layouts 2 and 3. In any other camera the settings stay on the card and the flash is not written, since the stock firmware may keep
  photos there (`0x1f9000` is its album's index).
- What the flash has counts before what a card has. At the first start with a card, the application copies the card's two files into it; the files stay, unused.
- The other programs find the volume and the calibration there too (`apx::volume`, `apx::multikeys`).
- The stock firmware keeps its settings at `0x1f8000`. A calibration of the keys has not been found in it: it has a table with a tolerance of 29 (`0x02078894`).

## The installer and the restorer (layout 1)

One body of writing code (`src/spi.rs`): what each may change is data, checked in the lowest function; no chip or block erase, no status
write. Both check chip, status, their own way of addressing against the driver's, USB power and battery level, and read the flash twice.
Nothing is written before SHUTTER. **Installer**: program, copy, starter, each sector read back, all checked again, then the four bytes.
**Restorer**: `BLDR` zeroed, every differing sector below `0x1f8000`, sector 0 last with `BLDR` at its very end; its copy of stock is
checked against the dump's checksum. Built programs are not kept in Git.

In the emulator: install, start from noise in RAM to the camera menu and a photo; update; restore, byte-equal to the dump; stuck and weak
bits, a locked chip, an interrupted starter sector, a half-written switch.

**An update** (`rust-sdk/flashwrite/run_emu_checks.sh`, on GitHub too): over the application the cameras have, only the
program's sectors are written, about 31 s at the chip's slowest; 6.7 s on the camera. The installer refuses another starter than its own, and a build of the
starter in another folder has two instructions in another order, so images for the cameras are made with the very file that was
installed: `flash_image.py --starter rust-sdk/flashboot/installed/flashboot.elf`. The program is packed with zopfli (`vpc deflate`), 4 %
smaller than with zlib. The installer can be started from the camera application's own list (`APPS/installer.elf`): no USB loader needed.

**If an update is interrupted.** There is one place for the program, so the old one cannot be kept. The installed starter then goes to the USB
loader, but with the stack that the loader does not come up with (`cold-start.md`): **on a camera it very likely restarts every six seconds
instead**, and BACK at power-on does the same. So while an update is written the first three sectors hold a small program (`rescue.rs`) that has
the corrected hand-over; only while those three are written, about 0.1 s at the start and again at the end, is there no whole program. In every case
**M at power-on** gives the stock firmware from its copy, and a card with `re/video/MOV00001.AVI` as `VIDEO/MOV00001.AVI`, `APPS/camera.elf` and
`APPS/installer.elf` then starts the installer again, with no USB loader (emulator, from both kinds of interruption). On the camera
M and the list of the launcher that the clip then started have been seen, with a whole program in the flash; an interrupted update has not.

**What the starter's time goes into** (2.1 s, emulator): about 1.5 s in its inflate, which goes bit by bit, 0.4 s waiting for the flash. The
kernel's own loader (`rust-sdk/kernel/src/flash.rs`), with tables and reading ahead, does the same in 0.75 s. The starter was left alone.
 With the chip made busy 300 ms an erase and 3 ms a page, the
writing takes 38 s. **Not done**: a sweep over every point where the writing can stop, for the programs as built. The emulator does not show
the battery or USB power measurement as the chip gives it.

### The update of the evening of 2026-12-25

**Installed on the camera at hand on the owner's yes**, the keys pressed over USB (`camtest.py`): 86 sectors in 6.7 s, "DONE, all read back". After a restart it starts from the
flash; with `APPS/autostart.elf` that program starts by itself, and `camtest.py stay` keeps the menu. Before it, from RAM: photo, play back, a program left by POWER (owner), the call-off
3 times out of 3. **Not tried**: PRINT held by a finger; a start by the cable with `autostart.elf` on the card; the way-back installer.

`rust-sdk/camera-app/build/camera.elf`, build `4441dd8260715fb6`, in place of `532abc7204576650`. What it adds: the wait of a second at most before
`APPS/autostart.elf`, which PRINT calls off; and the debug link's `call`. Packed 336,290 bytes of 344,064. Any write needs the owner's yes.

1. Make the installer, in the folder of the repository (the build must be this very one: `flash_image.py` prints it):
   `cargo vpc build rescue`; `python3 tools/flash_image.py --starter rust-sdk/flashboot/installed/flashboot.elf build rust-sdk/camera-app/build/camera.elf new.bin`;
   `python3 tools/flash_image.py payload new.bin payload`; `FLASH_PAYLOAD=$PWD/payload cargo vpc build installer`: `rust-sdk/flashwrite/build/installer.elf`.
   The same with the `camera.elf` of commit `a6eef71` gives the way back to the installed build. Have both ready, and on the card.
2. On the card: `APPS/installer.elf`, and for an interruption `APPS/camera.elf` (then `launcher.elf`) and `re/video/MOV00001.AVI` as `VIDEO/MOV00001.AVI`. No `APPS/autostart.elf`.
3. Cable in, camera on: Applications, `installer`, SHUTTER. It reads the flash twice and says what it will write: **"Our starter is in: an update of the
   program", 86 sectors in 083000..0d7000**. Anything else: BACK. SHUTTER writes, about 7 s. "DONE, all read back", then POWER held 2 s.

Written: 83 sectors, `0x083000..0x0d6000`, the first three twice. Nothing else: not the starter, the switch, the stock code, nor `0x1f8000..0x200000`.
Emulator, from the installed build's own list, on a flash with the settings of the camera at hand: the flash is then the image, the
settings and the album as before, and the new application starts; the installer of the old build then puts back every byte.

## The card start

`tools/cardboot.py` puts our header above the card's own partition table in sector 0, the stock bootstrap in 1..16 and a program after it,
all before the first partition, saves what was there and puts it back. In the emulator (the ROM's card routine called directly) it starts,
and stock still mounts the card. On the camera it did not start (above): the reset code, hidden, does not try the card before a flash with
a valid header, or does not try it at all; which of the two is **unknown**.

## The layout 1

Nothing of the stock flash changes but what is listed. Two ways into the starter were built and tried; **`jump` is the default**.

| | `jump` | `header` |
|---|---|---|
| Starter | flash `0x52618` (stock code a power-on does not run) | flash `0x0d7000` (stock photo frames) |
| Switch | flash `0x2618`: `FC 4F E1 D7` to `00 40 01 00` (`l.j 0x02050418`), bits only cleared | sector 0: first sector +0x24, count +0x28 |
| Program | a `build/NAME.elf`, deflated, at flash `0x083000` in the stock photo frames (which are lost), 344,064 bytes at most | the same |
| Stock settings | `0x1f8000..` untouched | the same |

The starter (`rust-sdk/flashboot`, 34 KB, the same bytes in both; it never writes the flash) is entered by the stock bootstrap, copies itself
to `0x02380000`, keeps the camera's supply on, opens a **300 ms window for BACK** once POWER is let go (waiting for that 2 s at most: POWER
hides every other key), then loads the program, checks its CRC and enters it with `r7 = 'SPIB'`. On BACK or anything wrong it goes to the
BootROM's USB loader. First picture of the camera app in the emulator: about 1.3 s after power-on.

Ways back, from the one that needs least to work:

| Way back | Needs | Proven |
|---|---|---|
| The ROM's loader, no valid header in flash | that fallback | read in the ROM, seen on sibling cameras |
| Hold BACK while plugging USB or pressing the reset hole, or hold BACK and press POWER | bootstrap, starter | emulator |
| A broken or absent program | bootstrap, starter | emulator |
| From the running app (`tools/ramlaunch.py`) | the app | the loader path runs on the camera from RAM |

Without a computer on USB the loader waits with a black screen until the reset hole or power is cut.

## Writing, restoring, and where it can stop

`python3 tools/flash_image.py plan IMAGE` (and `--restore`) lists the writes; `cuts` makes the flash as each interrupted write could leave
it (erases half done or with random bits risen; programs half done or with random bits fallen), and each was started in the emulator.

**Putting it on (`jump`)**: the order of the installer, above; stock starts as before until the four bytes.

**Bringing stock back**: the order of the restorer, above. From its first step to its last there is no header: **everything rests on the
ROM's loader**.

### The switch compared

| | `jump` (four bytes) | `header` (as the stock updater: header out first, in last) |
|---|---|---|
| Stock changed | photo frames, 12 sectors of code and one word | photo frames and sector 0; the code untouched |
| What a cut in the switch leaves | a word between the old and the new: stock, our starter, or neither | no header: the loader **if the fallback works**, else nothing |
| How long it takes | one program, 2 ms at most | one erase and about 18 programs: 50 to 350 ms |
| Flash operation | programs an already programmed word | ordinary erase and program |
| Restore | many sectors, needs the fallback | the same sectors but the code's |

**Both can zero `BLDR` without an erase.** The readable routine (`0x00100478`) accepts only `02 00` at +2 with `BLDR` at +4 and `55 AA`:
with `BLDR` zeroed first and written back last, a half-written sector 0 cannot show it except when its last write is complete. The
partition-table path (`0x00100730`) finds no other `BLDR` in the flash.

**The installer uses `jump`**: stock keeps starting until one short write, and nothing has shown that the ROM falls back here.

### The flash chips and a second program

- **ZB25VQ16** (`5e4015`, ours; Zbit datasheet, lcsc.com C495746): §7.2.1, Page Program writes "at previously erased to all 1s (FFh) memory
  locations"; §6.5, "Before this can be applied, the bytes of memory need to be erased to all 1s". **Programming our word again is outside
  what it promises.** It worked on our camera (flash write test, 2026-12-24, above). tPP 0.6 ms typical, 2 ms at most; sector erase 40 ms, 300 ms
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
- **A power-on runs little of the stock application**: with `0x52000..0x5c000` zeroed, stock starts the same (screen and counts). Its
  other modes, USB among them, were not tried: a cut during step 1 might leave a stock that starts but lacks something.
- **A power-on reads much of the flash**: `0x000000..0x080000`, `0x11e000..0x181000`, `0x190000..0x19e000`, `0x1be000..0x1c8000`,
  `0x1f8000..0x1fa000`; not the photo frames, hence our place there.
- **The flash chips differ** (`5e4015`, `856015`); a writer must accept these two and no other.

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
  not check our program**;
- if sector 0 is not a header but ends in `55 AA`, it is taken as a partition table and each partition's first sector is tried (`0x00100730`).

**The stock header's code** (+0x4c) reads sectors 1..16 (the 8 KiB "bootstrap") into on-chip RAM and calls `0x1238` there, which sets up
the RAM chip. Then the ROM copies the program to RAM and calls the bootstrap, which sets the clock (144 MHz), its stack at the top of
RAM and calls `0x02000418`.

**Sources** (a table at `0x00106230`, read by the hidden code, so **their order is inferred**): the USB loader `0x0010385c`, the **SD card**
`0x00103834`, the flash on other pins `0x001037f8`, the flash `0x001037bc`, then several serial ports. The card routine uses the pins of
this camera's card slot (bank A 0..2, `0x8344` bit 16) and the same header; in the emulator it starts the stock image from a raw card.

**A bad or blank flash.** On other cameras with this same ROM, shorting the flash's data lines while plugging USB in brought up the USB
loader `1908:3319` by itself ([research/spi-boot-recovery.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/spi-boot-recovery.md), [research/silvergear/](https://github.com/matu6968/appotech-sdk/tree/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/silvergear)): **so an unreadable header ends in the loader** (proven on
hardware, not on a 211646, and with a short, not a blank chip).

## The emulator, and what it does not show

`vpcemu --flash IMAGE --sram-noise --guard-boot` starts in the ROM's flash routine (`0x001037bc`), not at reset; calls into the hidden
1 KiB return at once. SRAM and the RAM chip hold noise. Invented: the sensors, printer, card and key ladder models, and what the clock,
the power chip and the RAM controller are before a program touches them. It does not restart after a watchdog reset.
