# Where the hardware reference's facts come from

The hardware reference ([docs/hardware](../docs/hardware/README.md)) names no program of ours and no place in the stock firmware: it says what the
hardware is and what to write to it. This note keeps what was taken out of it on 2026-12-26: for each page, the sentences that said which stock
routine or table a fact was read in, which of our programs relies on it, and which note tells the story; and for each register, who uses it and
where. It is the state of that day and is not kept in step with the pages. Paths of programs are those of that day too.

Addresses from `0x02000000` to `0x0207c3ff` are places in the stock firmware's code, at its address in RAM; the place in the flash is that less
`0x01ffde00`. `re/prepare.py` makes the disassembly. *Used by*: R the BootROM, B the bootstrap in the flash, S the stock application, P our
programs; `r` reads, `w` writes. `python3 tools/check_registers.py where NUMBER` gives the places in the code for a register.

The names below are older than the reference's, which now uses the usual terms (its glossary): *block* is a peripheral, *power chip* the PMIC, *RAM chip* the PSRAM, *selector* a pin mux field for the pins and a
supply output for `0x8868` and `0x886c`, *packer* and *block at `0xd000`* the run-length encoder, *memory copy* the DMA copy, *free counter* the free-running counter, *pulse output* the PWM output, *tearing line* the TE line.

What was added to the reference the same day, and where it was read:

| Fact | Where |
|---|---|
| The RAM chip's start, the clocks before it | the bootstrap, [bootstrap.md](bootstrap.md) |
| The header's bytes `0x38`–`0x4b`, the header's code | flash `0x00`–`0xbf`; the ROM's `0x100478` |
| The panel's commands | flash `0x7e884`; equal to `PANEL` in `rust-sdk/jt5295/src/lcd.rs` but for `21` |
| What a program started over USB finds of the panel (`camera/screen.md`) | the backlight: the six `logs/lcdprobe-*.json`, registers read in the loader after the stock firmware's hand-over, PMIC `54` = `21`, `0x8874` = `0x200`, `0x8348` = `b43`. The panel: the only routine that sends a table of panel commands is stock `0x02033a8c`; its callers are the set-up (`0x02034d3c`, the table of the panel's record at offset 72, flash `0x7e884`, which ends `3a 55`, `35 00`, `36 00`, `11`, `21`, `29`, `2c`) and a switch-off (`0x02033cf4`, `0x02033d4c`) whose table, the record's offset 76 (flash `0x7e684`), is 0 in this camera's flash, so it sends nothing; the reset line's routine `0x0202be60` is called from the set-up's reset sequence (`0x02002bac`) only; the hand-over to the loader (`0x02041674`) stops the watchdog, USB and the interrupts and sends the panel nothing. Run in the emulator to its menu, the stock firmware has the panel awake, on and inverted (`emu/core/src/bootrom_tests.rs`); the emulator does not reach the hand-over |
| The screen's pins and fixed registers, the 40 filter words | `rust-sdk/jt5295/src/lcd.rs`; the eight words at stock `0x0206ad54` |
| A sector written to a card, the bit that makes a transfer a sending, the end of a transfer | stock `0x0205c814` (send: `0x9890`, bit 15, `0x9894`, bits 4 and 5 of `0x9884`), `0x0205c7c0` (receive: bit 4), `0x02036500` (write), `0x0203647c` (command 12, then `0x0205c84c`: bit 1 of `0x9880`, bit 20), `0x020363e0` (command 13 until `& 1e00` is `800`), `0x0205c96c` (bits 22:21, bit 16); kinds of reply `0x0205c5a8`; command 41's argument `0x020367b0`–`0x020367d8` |
| The JPEG encoder's code entries | the table at stock `0x0206a364` (flash `0x6c564`), copied by `0x0202c87c`: all 348 entries are `(length − 1) << 12 \| code & fff` |
| The I2C's four steps, no "done" after a start | stock `0x0202b68c` (start), `0x0202b734` (send), `0x0202b784` (receive), `0x0202b6a8` (stop), a read at `0x020333c0`; the set-up, PD15 an input, `0x0202b588` |
| What the watchdog reads | [research/watchdog-power.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/watchdog-power.md), on another camera |
| The scaler's two sizes | stock `0x0202eec8` |
| The header's sector at `0x4f84`, the code that reads from it | the ROM's `0x1005a0` and `0x1006b0`; tried in the emulator only, from the flash and from a partition of a card (`emu/core/src/bootrom_tests.rs`) |
| The data cache's start, the range commands with no wait | stock `0x0202733c` (data cache), `0x02027380` (instruction cache), `0x020273c4`, `0x02027440`, `0x020274bc` (ranges of `0x180c`, `0x1814`, `0x1804`); `0x1810` at `0x020275d4` |
| Where the "in use" bit is set | stock `0x0203300c` (sets `0x8380`, clears `0x8100`), `0x020330b4` (clears both), the I2C's set-up `0x0202b5b4`, the screen's `0x02030a2c`; no write of `0x8380` in the bootstrap or the ROM |
| The microphone's stage, with the screen's reset bit in it | stock `0x0202c5d8`: `1000`, then `2c1f` |
| The card's pins | [sd-pins.md](sd-pins.md): stock `0x0205c39c`; the ROM's table `0x10670c` |
| The packer read backwards | [compositor.md](compositor.md): stock `0x020350a8`; the bytes' order within a word was seen in the emulator's model only |
| The alarm is written and never read | the callers of stock `0x0202a854` and `0x0202a8dc` (`re/calls.py`): `51` with four bytes, no `50` |
| The traps of the assembler | tried with binutils 2.42 on 2026-12-26 |
| The sensor table | flash `0x7f6bc`, 349 pairs, equal to `STK39_TABLE` in `rust-sdk/apx/src/stock_tables.rs` |
| The sensor input's 24 filter words | flash `0x7e704` |
| The JPEG block's 40 filter words, `0xc04c`, the ratios, 800 to `0xc0a4` | `rust-sdk/apx/src/jpeg/hw.rs`; stock immediates near `0x0203195c`, `0x02031fb4`, `0x0203264c`; `l.addi r4,r0,800` at `0x02032900` and `0x02032b10`. The eighth word of the 8-tap filter's second half is `ff02fa3f` in all three (`0x020319f0`, `0x02032074`, `0x020326e0`) |
| The JPEG encoder's tables written once | `0x0202c87c`, whose only caller is the encoder's set-up (`0x020325a8`), does nothing when its flag `0x02081328` is set, and no other code was found that names the flag |
| The horizontal ratio's two steps | stock `0x02031bbc`: the power of two for 1920 at most, then that for a quarter |
| Enlarging while encoding, and photos made of tiles | [jpeg-enlarging.md](jpeg-enlarging.md) |
| The sound filter | stock `0x0206a32c`, read high byte first by `0x0202bef4` |
| The flash SPI's fixed values, the chip's commands | `rust-sdk/jt5295/src/flash.rs`, `rust-sdk/flashwrite/src/spi.rs` |
| The USB start and endpoint 0 | `rust-sdk/jt5295/src/usb/core.rs`; the ROM's `0x105d20` |
| The power-on order | stock `0x0202ad48`, `0x0202af3c`, `0x0202a964`, `0x02027a84`–`0x02027b18`; `rust-sdk/jt5295/src/pm.rs`, `cold.rs` |
| The printer's waits, pins and bit order | `rust-sdk/apx/src/printhead.rs` (stock `0x0204a9dc`–`0x0204b054`); dot 0's side: [printer/photo-print.md](printer/photo-print.md) |
| The timers' pulse outputs and their pins | stock `0x02029428` |
| The key table | stock `0x02078894` |
| The order of access to the RAM | stock `0x02027c68` with the table at `0x0206a20c` |
| Building with stock binutils | tried on a computer with binutils 2.42 (`or1k-elf`), the output compared byte by byte |

## Pages

### README.md



**How things are written**

- (`0x02000000`) or are named as such.
- `0x0202a8dc` and other addresses from `0x02000000` to `0x0207c3ff` given as a source are places in the **stock firmware's code**, at its address in RAM; the place in the flash is
- *Stock firmware*: what the camera was sold with. *Bootstrap*: its first 8 KiB, which start the RAM chip. *Loader*: the BootROM's USB mode. *Our programs*, *our drivers*: those of
- this repository, in [rust-sdk/](../rust-sdk).

**How far to trust it**

- **M** · **Measured** on this camera, or seen there: a program of ours that relies on it works
- **F** · **Read in the firmware** of this camera or in its BootROM: what the code does. The meaning given to it is ours
- **O** · From the [notes on two **other cameras**](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/README.md) with this chip, and not checked on this one
- When a program of ours runs in the emulator only, that is said. **The emulator is not evidence**: some of what it does is invented
- ([its README](../emu/README.md) says what).
- This reference has one home for each fact; the notes in [re/](.) tell how it was found. If the two disagree, look at the date, then at the firmware, and correct the wrong

**Credits**

- The notes on the chip in [the SDK's `research/`](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/README.md) are by matu6968, from their C SDK (MIT licence, [LICENSE](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/LICENSE)); most of what is marked O comes from there. The time the sensors need after

### soc/overview.md



**The chip at a glance**

- The JT5295 is made by AppoTech, also seen as Buildwin; the stock firmware calls itself `Ax3295B-V3.0` ([AGENTS.md](../AGENTS.md)). It is a chip for cheap cameras: a small CPU, and hardware for everything a

**Specifications**

- Clock · 144 MHz as the stock firmware runs, 96 MHz in the USB loader · M · [cpu.md](cpu.md)
- RAM · 4 MiB, a separate chip or die at `0x02000000` · M
- Not found: a second CPU, floating point, a graphics processor, sprites or tiles, an infrared controller, Ethernet or radio. The stock firmware's device `ir` only switches a pin (the lamp).

**What a program needs**

- **Feed the watchdog** or stop it (`5500` to `0x880c`): the loader and the stock firmware leave it running ([clocks-power.md](../docs/hardware/soc/clocks-power.md)).
- [rust-sdk/jt5295](../rust-sdk/jt5295) does all of it; [rust-sdk/example](../rust-sdk/example) is the program to copy.

### soc/cpu.md



**CPU**

- [OpenRISC 1000 manual](https://raw.githubusercontent.com/openrisc/doc/master/openrisc-arch-1.4-rev0.pdf) is in the table below. Unless a line says otherwise, this page is measured on the camera (**M**, 2026-12-23) and
- its source is [re/cpu.md](cpu.md) and [re/interrupts.md](interrupts.md).

**What differs from the manual**

- Delay slot after a jump · yes · **none** (assemble with `.nodelay`). The stock firmware still has an `l.nop` after most jumps

**Registers**

- 32 registers, r0 to r31. r0 is always 0 by convention: the start code clears it (G). The compiler's use (G, and seen in the stock firmware's code, F):

**Instructions**

- `l.csync` are accepted. The stock firmware uses no multiply-accumulate, `l.ff1`, `l.cmov`, rotate or sign extension (F). Shifts use the low 5 bits of the amount.

**Caches and DMA**

- No block sees the caches ([cache.rs](../rust-sdk/jt5295/src/cache.rs), M: every driver of ours works this way).

**Exceptions**

- The vectors are 16 bytes each, from the base in register `0x0050` when bit 14 of `0x0018` is set, else in the BootROM. The stock bootstrap puts them at 0. Their numbers are the manual's divided by 16.
- `0x00`, `0x10` · reset · the bootstrap's stub

**Waiting, and using less power**

- No instruction that puts the CPU to sleep is known: the stock firmware uses only ordinary integer instructions (F), and the manual's power management register (`0x4000`) was not tried. Programs wait in loops. See

### soc/interrupts.md



**Interrupts**

- 32 lines, each sent to one of two vectors. Measured on the camera on 2026-12-23 (**M**) unless marked; source and logs: [re/interrupts.md](interrupts.md). Our programs' drivers are polled, but for one interrupt since 2026-12-26: timer 2 starts a picture at the right
- moment of the panel's refresh ([lcd.rs](../rust-sdk/jt5295/src/lcd.rs), `starter`; ran on the camera). The stock firmware does.

**Registers**

- `0x4814` · bit 1 set by the stock set-up; unknown

**Lines**

- The stock firmware's tables of handlers are at `0x0206a17c` (vector `0x50`) and `0x0206a104` (vector `0x80`), F.
- Line · Block · Stock handler · How the block is acknowledged · Known
- 0–3 · timers 0–3 · `0x02028f4c`, `f90`, `fd4`, `0x02029018` · `0x98a8` + 4 n, bit 5 · M (2, 3), F
- 4 · screen controller · `0x020307d8` · `0xa804` bits 8–12 · F
- 5 · power chip: a second has passed, alarm · `0x0202aa48` · `0x88e4` · F
- 6 · loudspeaker · `0x0202baf0` · `0x914c` · F
- 7 · pins · `0x02028a04` · `0x83cc` · F
- 8 · UART · `0x02028da8` · `0x908c` · F
- 14 · sensor input · `0x0202efa8` · `0xb00c` · F
- 16 · second JPEG block · `0x02031198` · `0xb8b0` · F
- 18 · microphone · `0x0202c230` · `0x9114` · F
- 21 · compositor · `0x0202e2b4` · `0xc80c` · F
- 22 · JPEG block · `0x02032320` · `0xc0b0` · F
- 23 · rotation engine · `0x0202dde4` · `0x89a8` · F
- 26 · parallel output · `0x0202daf0` · `0x9030` · F
- 27 · the block at `0xd000` · `0x0202e188` · `0xd014` · F
- 12 · not known; pending all the time in our programs, whatever the ADC does, its clock off included (M, 2026-12-25) · no handler · ?
- The stock firmware sends only line 7 to vector `0x80` (`0x0203d374`). The BootROM uses vector `0x50` only.

**What happens**

- A handler that calls C code must also save r9 and registers `0x0020` and `0x0040`, as the stock stubs do (F).

**Taking an interrupt, step by step**

- Before giving the CPU to another program (the loader included): clear bits 1, 2 and 14 of `0x0018` as [end.rs](../rust-sdk/jt5295/src/end.rs) does.

**Traps**

- The stock firmware leaves lines on. A program started after it must clear `0x4800` or never set the enable bits.
- `0x4804` had its meaning written the wrong way round in our first notes; the table above is what was measured.

### soc/memory-map.md



**Memory map**

- above `0x02400000` · nothing known. A load from `0x7ffffff0` stops the CPU for good. The bootstrap has a branch for a chip of 8 MiB, up to `0x027fffff` · M, F
- `0x02000000`–`0x023fffff` · 4 MiB · **RAM**, a chip of its own. Cached · M
- `0x00100000`–`0x001069ff` · 26.5 KiB · **BootROM**. Zeros from there to `0x0010ffff` in the [dump](../dumps/README.md). Its first KiB runs but reads as zeros; the copy channels cannot read the ROM at all · M

**On-chip RAM**

- `0x3500`–`0x4cff` · Sunday Drive, Windup Post · code of theirs that runs often (`apx::load_internal_code!`); taking a picture and printing leave it as it is · M
- `0x3400`–`0x34bf` · our programs · report of the last crash · M
- `0x1fec` · bootstrap · calibration of the battery's reference · M
- `0x1e6c`–`0x1f6b` · bootstrap · the ROM's stack page, to go back to the ROM · F
- `0x0100`–`0x1fff` · bootstrap · its code and variables · F
- After the stock firmware or in the loader the bootstrap is still there: the first KiB was read through the loader and equals the flash from `0x200` on (M).

**The RAM chip**

- Addresses · Stock firmware · Our programs
- top · `0x023ffffc` bootstrap's stack, `0x023fec00` stock heap's end · `0x023f9000`–`0x023fffff` the kernel (rust-sdk/kernel)
- heap from `0x02094340` · heap
- bottom · `0x02000000` code, 994 sectors of 512 bytes, then variables · `0x02000000` program, constants, variables
- (F for the stock firmware, [apx.ld](../rust-sdk/apx/apx.ld) for ours.) The chip loses its contents at power-off. Everything a program may use without asking is the 4 MiB, less the kernel if it wants to return to the launcher.
- The bootstrap starts the chip and finds its timing by trial (registers `0xf800`…, `PSRM:` in the log); after a start over USB from the stock firmware that is done. **While the CPU's clock is changed the RAM

**Alignment**

- compositor, JPEG, sensor input, loudspeaker · 32 bytes, as our drivers and the stock firmware do

**Registers**

- In Rust, `jt5295::spr::{read, write, set, clear, update}` ([spr.rs](../rust-sdk/jt5295/src/spr.rs)). From the computer, a running program's registers can be read through `apxd.py` (`re/bootrom-hidden/hand.py` shows how).
- What registers 1 and 3 return: `65803200`, then the CPU takes vector `0x20` at the next instruction; other numbers without a register do not fault (below, "Facts shared with the emulator"). A write there does nothing (M, [bootrom-hidden.md](bootrom-hidden.md)). A write

### soc/boot.md



**In short**

- From the flash of this camera: a bootstrap of 8 KiB in on-chip RAM sets the clock and starts the RAM chip, then the application is loaded to `0x02000000` and called.
- Sources: [re/bootrom-hidden.md](bootrom-hidden.md) (M for the order, seen one instruction at a time), the ROM's code from `0x100400` on (F). [listing.txt](bootrom-hidden/listing.txt) is the hidden KiB.

**The ROM's sources**

- **A valid flash always wins over the card** (M, by a restart and by a power-on, 2026-12-24). A flash or card without a header gives the turn to the next source (F, `0x1006d4`). A card started that way was seen in the emulator only.

**The header**

- At the start of the flash or card, or of a partition of the card; if the first byte is `eb` (the jump of a FAT boot sector) the ROM goes on behind it (F, `0x100478`). Offsets from its start, with this camera's stock values:
- Offset · Size · What · Stock
- `0x02c` · 4 · address to enter (`0x10070c`) · `00000000`, the bootstrap in on-chip RAM
- The stock header has **no check of the application**: a damaged one is started.
- The word that lets the flags set the key, `0x10017c`, was seen on the camera (M). Scrambled images start from the flash in the emulator, with the third part from either place, and not with another
- key ([bootrom-hidden.md](bootrom-hidden.md)). Flags 1 and 7 were not tried on a camera.

**The bootstrap in the flash**

- Flash `0x200`–`0x21ff`, copied to on-chip RAM from 0 (F; addresses are on-chip ones). It belongs to the stock firmware, but any program in the flash can keep it.
- `0x0300` · keeps the ROM's stack page at `0x1e6c`, calls the application at `0x02000418`

**State when a program starts**

- From the flash, after the bootstrap · Over USB, by the loader · From a program of ours
- Vectors · bootstrap's, at 0 · BootROM's, bit 14 clear (M)
- Caches · off (I) · off (I); **but the instruction cache keeps the stock firmware's code** if that ran before (M) · off (M)
- `0x4800` · `00808000`: lines 15 and 23 (M, after the stock firmware)
- Power chip · supplies as after a power-off: **the camera lives only while POWER is pressed** ([../camera/power.md](../docs/hardware/camera/power.md)) · as the stock firmware left them: on · on
- Pins · reset state, unknown · as the stock firmware left them: PA9 **high** (M)
- RAM · test pattern of the bootstrap · what was there; the program's file
- Registers were never read at power-on before the ROM runs. **A program should set all it relies on.** What ours set after a start from the flash, compared with the stock firmware: [re/cold-start.md](cold-start.md) (emulator only).

**Which way was it started?**

- There is no register that says so. What our start-up looks at ([cold.rs](../rust-sdk/jt5295/src/cold.rs)):

**The USB loader**

- The ROM's USB mode, `1908:3319`, name `BLDR v1.00`, a disk that takes a few commands of its own: read memory, write memory, call an address ([ramlaunch.py](../tools/ramlaunch.py) uses them). It restarts the camera a few seconds after the last
- USB traffic (M). How to get there: a camera without a valid flash and card; the stock firmware's command `0xDA`; or a program that jumps there:
- Clear bits 1, 2, 14 of `0x0018`, bit 15 of `0x4800`, bits 0, 2, 18, 19 of `0x9840`; set bit 3 of `0xd804` (as the stock firmware, `0x0203c1cc`).
- **Stack in on-chip RAM**: the one the program was given, or `0x4f6c`. With a stack in the RAM chip the loader did not come up (M, 2026-12-25): it changes the clock, and the RAM chip does not answer meanwhile (I).
- Code: [end.rs](../rust-sdk/jt5295/src/end.rs). From a program in the RAM this works; from one started from the flash, step 5 was corrected since and not tried again on the camera.

**Routines of the ROM**

- They are fixed in the chip, so they can be called. No program of ours does, but for the loader's entry. Arguments as read in the code; none was tried unless said.

**Traps**

- A file named `DestBin.bin` in the root of a card makes the **stock firmware** erase the whole flash at power-on and program the file, with no check
- ([stock-updater.md](stock-updater.md)). Never put one there.

### soc/bootrom.md



**The BootROM, as pseudocode**

- **How it is known.** F throughout: read in [dumps/bootrom.bin](../dumps/bootrom.bin), which has no names: names of routines, variables and bits are ours. The first KiB reads as zeros and was worked out on the
- camera ([bootrom-hidden.md](bootrom-hidden.md), M). What was also seen on a camera or tried in the emulator is said where it stands. Code for parts this camera does not have (NAND flash, clocked port, a RAM chip on

**Variables**

- `mode`, from the header's byte `0x39` (stock `08`):

**Header: find, load, start**

- f = h + (h[9] + 1) * 16                    // the fields: h + 0x20 in the stock header
- **A wrong CRC**, with bit 7 of byte `0x39` set, ends in `fail` like a missing header, and the start-up goes on with the source before. Tried in the emulator (2026-12-26) with the stock flash and that byte changed from `08` to `88`: sources 5, 4, 3, 2,
- then the USB loader; with the CRC field equal to what the register gave, it starts. The emulator does not work the CRC out (its register keeps `ffff`), so **how the chip computes it is not known**.

**What a header's code can call**

- The stock header uses 12 with an empty table, then 24 to read sectors 1 to 16 to on-chip address 0, then calls `0x1238` there.

**USB loader**

- (bytes 5 to 8), in the direction of the command, and calls `b` (bytes 9 to 12) before sending or after receiving, unless it is `ffffffff`. With `f` = 0 it runs `b`. There is no limit on any address. The multi-byte fields are little endian, unlike in SCSI. Our
- [tools](../tools/ramlaunch.py) use it.

**Clocks, power, RAM chips**

- A RAM chip on `0x98c0`, not this camera's (which has its own set-up in the flash's bootstrap):

### soc/clocks-power.md



**PLL1, the CPU's clock**

- 144 MHz · `112a8800` · `1123` · stock bootstrap, our programs
- 144 MHz, other reference · `04650000` · `1163` · the bootstrap's other branch (I)
- (M, [clock.rs](../rust-sdk/jt5295/src/clock.rs), which also makes sure that the block is whole.) Before it: timer 0 must run (`0x9800` = `721`, `0x9808` = `3fff`), and USB be detached: changed under a live link, USB could not send in 9 starts of 100 (M).

**Clock gates**

- `0x8840` and `0x8844`: **1 stops the block's clock**. A block whose clock is stopped does not react; open its gate before the first write (stock `0x02027730`).

**Dividers**

- Flash · `0x924c` · 36 MHz / f − 1 in the stock code · F

**Resets**

- **One block**: `0x8880`, 0 = held in reset: bit 1 second JPEG block, 2 JPEG block, 3 rotation engine, 4 the block at `0xd000`. Clear, wait a moment, set (stock `0x0202778c`; `0x02031164`). Our JPEG driver waits 1 ms each time.

**Watchdog**

- (M, times 3 to 7, [unchecked](../rust-sdk/unchecked/README.md); first timed on another camera, [watchdog-power.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/watchdog-power.md). 0 to 2 were not timed.) The stock firmware uses 6, the ROM 5 (`5001d`), our library 5, fed by `service::poll`.
- The watchdog goes on through a crash and through a long wait of ours. It does not switch the camera off, and a program cannot tell afterwards that it was the cause.

**Analog supplies of the chip**

- `0x8868` and `0x886c` hold small regulators, "selectors" in our notes after the first argument of the stock routine `0x020275f0`.
- (F, M.) What voltage a level gives was not measured. 20:16 of `0x8868` is a trim that the bootstrap takes from the third factory word.
- On one camera (M, 2026-12-25, read from those copies; the first is kept already XORed): `00000000`, `00000043`, `ce000000`. So the first gives a key the plain constant `5e0651f1`, as if it was never set (I), the battery's calibration is 737 + 67 = 804, and the trim is `e`. Another camera's were not read.

**Using less power**

- Close the clock gates of what is not used, as the stock firmware does before it goes off (`0x02027ba8`: 27, 26, 31, 25, 29, 24, 30, 7, 22, 20, then selectors 1 and 0).

### soc/gpio.md



**Pins**

- Five banks, A to E, of 16 pins; which of the 80 leave the chip's package is not known. What each does on this camera: [../camera/board.md](../docs/hardware/camera/board.md). Sources: stock routines `0x020281dc`–`0x02028740` (F), our
- [gpio.rs](../rust-sdk/jt5295/src/gpio.rs), which works on the camera (M), [research/gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md) (O).

**Registers of a bank**

- `0x8180` · its stock routine is not called · ?
- **A pin of the program's**, as the stock firmware does it (`0x0203300c`): set the bit in `0x8380`; clear it in `0x8100` and `0x8140`; direction; clear the two forces; pulls. For an output write the level first, so that it never shows the other one.

**What is routed where**

- Each function that can be on several pins has a selector, a field that takes the number of a choice (stock table `0x0206a26c`, routine `0x02027f98(selector, choice)`). 0 is "nowhere" where known.
- 3 · `0x8340` 4:0 · UART input · 0 by the stock firmware
- 8, 9, 10, 11 · `0x8344` 15:12, 11:8, 7:4, 3:0 · pulse outputs of timers 3, 2, 1, 0 · 1 to 10 exist; pins in the stock routine `0x02029428`

**Pin interrupts**

- Read in the stock firmware (F, `0x020288ac`–`0x02028a98`); not tried. Line 7, 16 sources, one handler each in a table at RAM `0x02081284`. **Which pin is source n is not known.**

### soc/timers.md



**Timers**

- 0 · `0x9800` · `0x9804` · `0x9808` · `0x980c` · `0x98a8` · 0 · **32768 Hz clock**, started by the ROM; every driver of ours counts time with it. Leave it
- 1 · `0x9810` · `0x9814` · `0x9818` · `0x981c` · `0x98ac` · 1 · free in our programs
- 2 · `0x9820` · `0x9824` · `0x9828` · `0x982c` · `0x98b0` · 2 · starts a picture at its moment, by interrupt ([lcd.rs](../rust-sdk/jt5295/src/lcd.rs))
- 3 · `0x9830` · `0x9834` · `0x9838` · `0x983c` · `0x98b4` · 3 · free; measures cycles in our tests
- Sources: stock `0x02029040`–`0x02029950` (F), [cpu.md](cpu.md) (M).

**Control**

- 0 · with bit 3: counts and interrupts. The stock firmware sets and clears the two together · F
- The counter goes from 0 up to the period, then starts again. The period register holds the number of steps less one; 16 bits (the stock firmware refuses more).

**Timer 0, the time**

- After a power-on the control register takes a write only after a while: write `721` until it reads back (F, M: [clock.rs](../rust-sdk/jt5295/src/clock.rs)).

**A regular interrupt, or a stop watch**

- As the stock firmware does (`0x020290a4`), f times a second from timer n:

**Pulse output**

- Stock `0x02029428(timer, choice, frequency, duty)`; not tried by us (F). Period = 144 MHz / 2 / f − 1, compare = duty x period / 100, status = `30`, control = `802`, and the choice of a pin in selector 11 − n ([gpio.md](../docs/hardware/soc/gpio.md)). Nothing on this camera is known to use it.

**Free counter**

- 32 bits: `0x9900` = `42` clears and starts it, `40` stops it; `0x9904` = `ffffffff` its limit; `0x9908` the count (F, `0x0202939c`). The stock firmware gives up a wait at `2aea53ff`, which is 5 s at 144 MHz: so it

### soc/adc.md



**ADC**

- One converter of 10 bits, 0 to 1023, for all channels. Works on the camera (M) as in [adc.rs](../rust-sdk/jt5295/src/adc.rs); stock `0x0202c11c`–`0x0202c1e0`, `0x02032c74` (F).
- One reading after the other on the same channel took 4.0 us each (divider 71); a reading by our driver 25 us, 14 of them its wait for the input to settle, so **its conversion takes about 11.5 us** and not 4. A
- loop that watches bit 6 agrees with 11.5, and divider 127 gave the same length as 71 (I, by running the same programs in the emulator). Why readings in a row are shorter is not known.
- The bits are decided one after the other while the input goes on moving: a key that changes during a conversion gives 896, 960, 511, 767 and the like (I, from [settling.csv](keys/settling.csv)). That wait can be shorter for the keys: channel 3 after channel 9 read
- right with 5 looks at the register in place of 200, and wrong with none (M, 2026-12-25). Our driver gives up after 5 ms.
- **No interrupt and no free running found** (M, 2026-12-25). Each unknown bit of `0x9170` (5, 8 to 31) and of `0x9174` (7 to 31) was set, alone and all at once, and a conversion done with every interrupt line looked at
- in turn: none followed it, and one start gave one conversion. (Of the first round, the lines for bits 5 and 8 were lost from the log; bits 5 and 8 were looked at again with line 12 only.) The stock firmware polls too
- (`0x0202c1d8`). An interrupt that needs a register outside this block is not ruled out. The full scale is probably the supply of the keys' resistors, since no key reads 1023 (I).

### soc/uart.md



**UART**

- One UART, 8 bits, no parity, 1 stop bit as far as the stock firmware sets it. Stock `0x02028da8`–`0x02028f48` (F), [console.rs](../rust-sdk/jt5295/src/console.rs).
- Interrupt line 8, for received bytes; the stock firmware sets a handler and leaves it off.

**On this camera**

- The BootROM and the stock firmware send their messages on **PA7**, 115200, from power-on. PA7 is also the blue LED and the paper sensor, so our programs give the UART no pin and use the USB log instead. No input is connected as far as known; the ROM's

### soc/i2c.md



**I2C**

- Two controllers of the same layout. The first speaks to the image sensors and works on the camera (M, [sensor.rs](../rust-sdk/apx/src/sensor.rs)); stock `0x0202b588`–`0x0202b7d4` (F).
- **Read one**: start, address, register, stop; start, address + 1; set `28`, wait, read `0x9098`; stop. The stop between the two halves is how the stock firmware does it.
- The stock firmware's waits have no end: with no device or no pull-up on the clock they could hang. Ours stop after 3 ms.
- **Never use the second one on this camera**: PD0 is a phase of the paper motor. The stock firmware has the routine and is not seen to call it with that bus.

### soc/spi-flash.md



**Flash SPI**

- The controller that reads and writes the flash chip. What the flash holds: [../camera/flash.md](../docs/hardware/camera/flash.md). Reading works on the camera (M, [flash.rs](../rust-sdk/jt5295/src/flash.rs)); stock `0x02029e74`–`0x0202a2f0` (F).

**Registers**

- Real clock on the pin: 144 MHz / 4 / (n + 1) by the stock firmware's arithmetic; 4096 bytes take 5.5 ms (M), which fits 6 MHz on one line.

**One command**

- Commands the stock firmware sends (F, [flash-id.md](flash-id.md)): `9f` identity, `03` read, `05` status, `06` allow a write, `02` program a page of 256 bytes, `20` erase 4 KiB, `d8` erase 64 KiB, `c7` erase all. The chip

**The key**

- With bit 5 of `0x9000` set, what comes in is XORed with a sequence (M, 2026-12-25, [bootrom-hidden.md](bootrom-hidden.md), exact over 4,352 bytes). `0x9268` is the state of a 32-bit shift register, `0x9264` its feedback:
- The ROM's start-up can set a key from the first factory word, with feedback `eff43caf`. The stock flash is not changed this way. Whether data **sent** to the chip are changed too was not tried, since a changed command could be an erase.

### soc/sd.md



**SD card controller**

- Runs on the camera with one data line (M, [sd.rs](../rust-sdk/jt5295/src/sd.rs)); stock `0x0205c39c`–`0x0205cb78` and `0x0203670c` (F). Rates and cards were studied on other cameras: [research/sd.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/sd.md), [research/sd-write.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/sd-write.md) (O).
- **On this camera the other three data lines are on the motor's pins** (PA3, PE10, PE11): one line only. The stock firmware never uses four ([sd-pins.md](sd-pins.md)). No pin says whether a card is in or whether its lock is set.

**Registers**

- 3, 31 · high speed (stock `0x0205cacc`)

**Set-up**

- The stock firmware identifies cards with divider 239, 600 kHz, over the 400 kHz of the specification; it works.

**Traps**

- The stock firmware's `DestBin.bin`: [boot.md](../docs/hardware/soc/boot.md).

### soc/usb.md



**USB**

- [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md)). Our driver [core.rs](../rust-sdk/jt5295/src/usb/core.rs) runs on the camera (M) as disk, webcam, microphone and debug link. As a host: not known to be possible.

**Packets**

- **No DMA to the RAM**: packets are in a memory of 4 KiB at `0x8000` that the CPU reads and writes in words (O). Our layout:

**Start**

- The core needs the transceiver first. Our order, the BootROM's (`0x105d20`; M): mask line 15; bit 31 of `0x884c`; `0x9840` in five steps with waits of 1, 1, 10, 1, 1 ms; `0x9870` 31:30 = 2; `0x8850` 25:24 = 3 with bit 27 cleared; open bit 0 of `0x8844`; 100 ms;
- `0xd804` = `1f` and wait for its bit 3; `0xd800` = `f0`, `0xd808` = 0, bits 12:11 of `0xd80c`; `0x984c` = `8000`; then the core. The stock firmware's order differs (`0x0202cee8`), it writes `0x9840` from `21307400`. What the bits of `0x9840` are is not known.

**The other controller**

- `0xd840`–`0xd850` copy a packet between two addresses: control, address, address, length less one, and bit 0 of `0xd844` when done (F). The stock firmware has the copy routine; no caller was found.

**Traps**

- The answer to "set address" counts only after the status stage (G, and in our driver).

### soc/display.md



**Screen: compositor and screen controller**

- Our [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) works on the camera for one picture without overlays (M). The rest is read in the stock firmware, which draws its menus with overlays (F), and tried with
- [rust-sdk/compositor](../rust-sdk/compositor/README.md) ([story](compositor.md)), where M stands for what the program measured, or what was seen on the camera's screen (photographs of every page, 2026-12-26): `0x02030300`–`0x02030aff` for the controller, `0x0202e228`–`0x0202ef40` for the compositor.

**From picture to panel**

- **Main picture**: NV21, that is one byte of brightness a pixel, then for each 2 x 2 pixels one byte V and one byte U, in a plane of its own. Widths and heights are even; both planes and the bytes from line to line are multiples of 32. The stock driver has no field for another format (F), and none of the bits 4, 5, 6, 11, 12, 19 and 21 of `0xc818` gives one (M). With `0xc81c` = 0 instead of `707` the colours are gone (M): their strength? The stock firmware shows its pages without writing it (F), so it is not 0 after a reset (I).
- A full frame takes about 12 ms at this camera's bus speed (M: 165 in 2 s one after the other, [interrupts.md](interrupts.md)). The CPU is free meanwhile. **Bit 7 of `0xc818`, the scaler, is needed even at 1 to 1**: without it the rows come out scrambled (O, and kept).

**The scaler**

- Ratios in `0xc920` (across) and `0xc924` (down): (source << 16) / target. `0xc928` = size before, `0xc92c` = after (F, `0x0202ed60`). 40 words of filter from `0xc880`; the one stock table is at `0x0206ad54`.
- **We have not made it enlarge or reduce anything**, and the stock firmware only ever asks for 1 to 1 (both callers, `0x02033a1c` and `0x02034c08`, F).
- `0xc820` is the size of what is read from memory. With the small size there, as the stock routine would have it, enlarging stops: bit 7 of `0xa804` comes, bit 0 of `0xc80c` never does (M).

**`0xc818`, parts on**

- 21, 31:22 · on, and a number, the sum of two of the panel's settings less one (`0x02034340`): a line? · ?
- **The order.** The addresses in `0xc828` and `0xc830` are those of the pixel read first, not of the picture; it may be the last byte of a line. The stock firmware's rule (`0x0203dd14`, F), for a picture of w x h, `pitch` bytes a line:
- overlays stay as they are (M, orders 3 and 4). The stock firmware does not use 4 and 5 here: it turns the picture with the [rotation engine](../docs/hardware/soc/copy.md), then sends it in the order 0 or 3 (`0x0203df68`, F).

**A landscape picture in the panel's order**

- went from 29 to 24.5 pictures a second (M, 2026-12-26, a buffer of 320 bytes a line at a multiple of 32; the picture itself was whole). With the [rotation engine](../docs/hardware/soc/copy.md) first, then order 0, the 8.4 ms stay and the game makes 27.5: that is what `Display::present` does.
- What each way of sending takes from the CPU, in 512-byte pieces of work on the RAM a second while pictures go out one after the other (M, 2026-12-26, [log](compositor/camera-2026-12-26-costs.log)):
- Fit · **It has to lie inside of what goes out.** 256 wide in 240, each line starts 16 pixels late; at −8, −4 it does not show at all, though the stock routine takes signed places · M

**The controller's events**

- 0, 1, 2 · the stock firmware has hooks for them and sets none that we found · ?

**Tearing, or when to send**

- Or let the interrupt do step 3, as the stock firmware does. On this camera an event comes every 19.04 ms (M), and a full frame takes about 12.

**Single bytes**

- `0xa858` = byte, then wait for bit 31 of `0xa804`. Whether it is a command or data is a pin of the program's (PE2 here): the stock firmware waits about 200 loops after changing it. For set-up commands and small things; too slow for pictures.

### soc/capture.md



**Sensor input**

- The block at `0xb000`–`0xb1e8` takes the 8-bit bus of an image sensor and writes pictures to the RAM by itself, scaled if wanted. Works on the camera: [capture.rs](../rust-sdk/apx/src/capture.rs) (M), written after the stock firmware, `0x0202ef94`–`0x0202feb0` (F). The two sensors, how they

**Paths**

- sensor --> window --+--> raw picture (0xb040.., 0xb050..)          not used by our programs
- **To the JPEG block**: the stock firmware's way to make films; the pictures do not pass through the CPU ([jpeg.md](../docs/hardware/soc/jpeg.md)) (F).

**Events: `0xb00c`**

- 15:14 · looked at by the stock firmware · ?
- After an error the stock handler, and ours, does this: bit 4: bits 27:26 of `0xb000` to 1, and bit 18 of `0xb018` off and on; bit 6: bits 6 of `0xb014` and 18 of `0xb018` off, acknowledge, both on.

**Traps**

- **The stock firmware stops for good after more than 100 errors with no good event between them** (`0x0202f0f0`–`0x0202f0fc`): a program that starts it with a wrong clock or pin sees a frozen camera.
- 640 x 480 at 12 pictures a second is what the sensors give with the stock table, not a limit of the block, which is unknown.

### soc/jpeg.md



**JPEG**

- Two blocks, much alike: the first (`0xc000`, line 22) encodes and decodes pictures in RAM; the second (`0xb800`, line 16) encodes what the sensor input sends. Ours: [jpeg/hw.rs](../rust-sdk/apx/src/jpeg/hw.rs), run on the camera both ways (M). Stock: decoder `0x02031c80`–`0x02032570`, encoder
- `0x02032574`–`0x02032b24` (F). Names such as `JPCON1` are the maker's: the stock firmware prints the registers with them. The study of another camera: [research/jpeg.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/jpeg.md) (O).

**Encode**

- `0xc000` · `0040ec01`, field 26:23 = number of the quantizer set, 8 in ours
- Three overlays can be put on the picture while it is encoded, `0xc050`–`0xc074`: the stock firmware's way to stamp a date (F, I).

**Second block**

- each picture of the sensor (bits 19 and 20 of `0xb018`); field 26:23 of `0xb800` chooses among the quantizer sets, which the stock firmware moves up and down to keep the size of films steady (F). We have never driven it.

**Traps**

- Files from other cameras are often progressive or have sampling this block does not take; ours falls back to a decoder in software.

### soc/audio.md



**Sound**

- A converter for one loudspeaker and one microphone, each with its DMA, 16 bits, one channel. There is no sound generator: every sound is computed by the CPU into samples. Both work on the camera (M), the loudspeaker at 8, 16 and 32 kHz, the microphone at 16 and 32: [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs),
- [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs), what they share in [mod.rs](../rust-sdk/jt5295/src/audio/mod.rs). Stock: `0x0202bab0`–`0x0202c6e0` (F). Studied on other cameras: [research/audio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/audio.md), [research/microphone.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/microphone.md) (O).

**Registers of the converter**

- 15 · filter: `800000` + i << 18 + coefficient, i from 0 to 26 (table at `0x0206a32c`) · F
- Rates, field 7:4 of register 0, from the stock table (`0x0206b2d0`): 0 48000, 1 44100, 2 32000, 4 24000, 5 22050, 6 16000, 8 12000, 9 11025, 10 8000. Those of 2, 6 and 10 were measured (O) with the CPU at 144 MHz.

**Playing**

- Our blocks are 16 to 32768 samples, a multiple of 16, on a multiple of 32 bytes; what the block itself needs is not known.

**Recording**

- Gains: the last digit of `0x9110` and the digits of `0x9118`; four of them, all 5 in the stock firmware (I). The first milliseconds hold a step from the analog part.
- Whether both can run at once was not tried by us; the stock firmware does not need it.

**Interrupts**

- Line 6 loudspeaker, line 18 microphone. Our drivers leave both masked and look at the state often enough: once per half block.

### soc/copy.md



**Blocks that move data**

- Everything here but the first section is known only from the stock firmware's code (F). None of it is needed to use the camera; it may save the CPU work.

**Memory copy**

- Three equal channels, at `0x8900`, `0x8910` and `0x8920`; the stock firmware's routine is at `0x020277cc`, the ROM uses them too. Channel n:
- Clean the source from the data cache first and drop the destination after. **They cannot read the BootROM** (M, [bootrom-hidden.md](bootrom-hidden.md)). Speed against a loop of loads and stores, alignment

**Rotation engine**

- `0x898c`–`0x89a8`, line 23. **Turns a picture by a quarter to the left**, always that way: the last column of the source becomes the first line of the result (M, every byte compared; sent to the panel, whole and upright, seen 2026-12-26). It is what the screen wants: a landscape picture comes out in the
- [panel's own order](../docs/hardware/soc/display.md). The stock firmware's use is at `0x0202dc5c`–`0x0202dd8c`.
- Gate `0x8844` bit 2 open. `0x898c` = 1, bit 2 to interrupt; **bit 1: one plane of bytes only**, as an overlay (F, `0x020350a8`; M). `0x89a8` = 1.
- compositor's order 3, as the stock firmware does (F).

**Block at `0x8980`**

- Three registers: control `0x8980` (0 on, 1, 2), two coordinates in `0x8984`, a size or second place in `0x8988`. Set by `0x0202d834`, turned on by `0x0202d8b0`; the error handler of the sensor input calls `0x0202d8f4` on it, so it goes with the picture that comes in. The time stamp or a mark? Unknown (?).

**Block at `0xd000`**

- Line 27; `0x0202df14` starts it and returns, `0x0202e080` waits for the end. **It packs runs of equal bytes**, for the overlays of the screen (F by the place of its calls; the format M):
- Gate `0x8844` bit 1 open. `0xd018` = 1; bit 4: read backwards, which turns a picture by a half; bits 12 and 13, set by `0x0202df14`, changed nothing in what we gave it (M).

**Second SPI**

- `0x9010`–`0x9020`, `0x0202a37c`–`0x0202a654`; the BootROM can look for a flash on it, on other pins.

**Parallel output**

- `0x9024`–`0x903c`, line 26, `0x0202d99c`…; pins PC5–PC10 with PE1–PE4, or PD4–PD13. Control, a value, a divider, and a DMA by words that starts when `0x9038` is written; bit 0 of `0x9030` done. It looks like a bus for a screen with a memory of its own. **Nothing in the stock firmware calls it.** On this camera

**Order of access to the RAM**

- `0x92a4`–`0x92e0` give each of a dozen users of the RAM chip a priority and a limit (`0x02027c68`). Which is which is not worked out; the values the stock firmware leaves are in [registers.md](../docs/hardware/soc/registers.md).

### camera/board.md



**Parts**

- No infrared part, no radio, no accelerometer and no second chip with a program are known on it. The stock firmware calls the lamp's driver "ir".

**Pin table**

- PA7 · both · **paper sensor** (0 = paper; valid only with PB6 high); **blue of the status LED** (1 = lit); **UART** output of the BootROM and the stock firmware · M
- How to drive a pin: [soc/gpio.md](../docs/hardware/soc/gpio.md). Sources: [AGENTS.md](../AGENTS.md), the driver of each part.

**What must not be done**

- Never raise PB6 while PA9 is high: drive **PA9 low first** · PA9 heats all the time it is high. The stock firmware leaves it high, so a program loaded into RAM finds it so
- Leave **PE15** alone · nobody knows what it does; the stock firmware sometimes drives it low
- Never put a file named **`DestBin.bin`** in the root of a card · the stock firmware erases the whole flash at power-on and writes the file in its place, unchecked

**USB**

- What a computer sees (F M, [usb-entry.md](usb-entry.md)):
- `0219:3280` · stock firmware with a card it accepts: disk. Takes command `0xDA`, which goes to the loader
- `1908:3282` · stock firmware without: webcam and microphone
- `1908:3319` · the ROM's loader ("BLDR"), and our programs' debug link
- The stock firmware decides once, when the cable is plugged in: a card that is not ready then gives the webcam. The controller: [soc/usb.md](../docs/hardware/soc/usb.md).

### camera/screen.md



**Screen**

- A panel of 240 x 320 pixels with an **NV3030B** controller, 8-bit bus, RGB565. How the chip sends pictures to it: [soc/display.md](../docs/hardware/soc/display.md). Ours: [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) (M).

**Orientation**

- To avoid the break, turn the picture in RAM (by the CPU or the [rotation engine](../docs/hardware/soc/copy.md)) and send it with `00`, from the tearing event. It need not start at the event: writing takes 12 ms and a refresh 19, so one that starts 7 ms or more after it is not crossed either (`lcd::send_untorn`; DOOM on the camera, no tearing seen, owner, 2026-12-25; Sunday Drive, turned by the rotation engine and started by a timer, the same, 2026-12-26).

**Commands used**

- `20` · not inverted: **use this one**. The stock table has `21`, right for its own pictures but not for pixels sent by the CPU
- **Set-up**: reset line high, low, high, with 50, 100 and 50 ms (stock: 10, 10, 50, 200, 50); the table; then the backlight, once a picture is in place. The panel keeps its picture memory over a reset (M): lit too early, it shows the last program's picture.

**Timing**

- Sending a full frame · 12.1 ms: 165 one after the other in 2 s ([interrupts.md](interrupts.md)). A game's log says 14.3 with the program's own delays ([drive](../rust-sdk/drive/README.md)) · M
- The refresh is the panel's own clock's, and can be set (G; tried since, M: [screen-refresh.md](screen-refresh.md)): command `b1`, three bytes, extra clocks in a line, extra lines in a refresh, divider of the clock; `b5`, the blanking around the picture. The stock table, and ours, send `0f 02 04` and `02 02 0a 14`, the datasheet's values after a reset: 52.5 Hz is what this panel does with those.

**Reading back**

- `45` (G). None of the screen's known pins is that line, and after such a command nothing drives the data lines ([how it was tried](screen-pins.md), M). Where the

### camera/keys.md



**Keys**

- Seven keys on one wire: ADC channel 3. Each key connects its own resistor to ground, against one to the supply (M: all pairs measured, [keys/README.md](keys/README.md)). There is no interrupt from a key: read the value every 5 ms or so ([keys.rs](../rust-sdk/jt5295/src/keys.rs)). How to read a channel:

**Values**

- Key · Place · Read (mean, range) · Stock table
- The stock firmware takes a key when the value is within 29 of its table (`0x02078894`). Both firmwares wait until it has been the same for some time (ours 20 ms).

**Several at once**

- With the one-key table, PRINT + DOWN looks like M. A program that lets keys be held together needs the pairs: `apx::multikeys`.

### camera/sensors.md



**Image sensors**

- Two of the same kind, on one bus, **one at a time**: index 0 is the front lens, index 1 the selfie lens on the screen's side, whose picture is mirrored (M). ID `39` at register 1 of page 0, I2C address `42` to write and `43` to read. The type is not known by name: `39` is only what the register says. Ours:
- [sensor.rs](../rust-sdk/apx/src/sensor.rs) (M), notes [sensor/notes.md](sensor/notes.md) (F). The picture's way into RAM: [soc/capture.md](../docs/hardware/soc/capture.md).

**Start**

- Write the table: 349 pairs of register and value, 10 ms after the first. It is in the flash at `0x7f6bc` and in [stock_tables.rs](../rust-sdk/apx/src/stock_tables.rs).
- The result: 640 x 480, YUV, about 12 pictures a second in normal light (M). The stock firmware knows three more kinds (IDs `3a`, `35`, `20`), all of 640 x 480: other makes of this camera may have them.

**Registers of the sensor**

- In pages chosen by register `fd`. The table and our code leave page 1. Meanings were found by trying, on another camera with the same ID (O, [camera-controls.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/camera-controls.md)); **on this camera only the ID, the table and the orientation have run**.

### camera/printer.md



**Printer**

- A thermal print head of **384 dots** and a stepper motor, both driven by the program pin by pin: no block of the chip helps. Ours: [printhead.rs](../rust-sdk/apx/src/printhead.rs), which prints as the stock firmware does (M). Story and measurements: [photo-print.md](printer/photo-print.md), [printer1.md](printer/printer1.md) to
- [printer4.md](printer/printer4.md).

**A job**

- Interrupts off. PB6 high. Wait as the stock does. Paper there? Thermistor above 404?
- Feed: 80 lines after a page in the stock firmware, so that the paper can be torn.

**Heat**

- The pulse, in units of 1.667 us (M: the stock busy loops last 1.333 times what their name says), is chosen by the thermistor at the start of the job, plus something for the number of dots on:
- (F `0x02049a74`, `0x0204abe8`, `0x0204b054`.) Densities 1 to 3 add 27 each in grey, 30 each in black and white, over 18. The stock firmware adds for a low battery; ours takes it as full. Limit of ours: 120 units, 200 us; 201 with density 3.

**Times**

- pause between two jobs · none in the stock firmware · F

**Traps**

- The stock firmware leaves PA9 **high** after its set-up (`0x0204ab54`).
- After a start from the flash the pins have to be set up as `0x0204a9dc` does: `printhead::cold_setup`.
- Paper width, dots to the millimetre and the head's type are not in our notes.

### camera/power.md



**Power, clock, lamp**

- Supplies, backlight and time of day are in a small **power chip** that the main chip talks to on a serial bus. Which part it is, or whether it shares the main chip's package, is not known. Ours: [pm.rs](../rust-sdk/jt5295/src/pm.rs), [cold.rs](../rust-sdk/jt5295/src/cold.rs), [end.rs](../rust-sdk/jt5295/src/end.rs).

**The bus**

- `0x88e0` control, `0x88ec` data (F `0x0202a668`, `0x0202a854`, `0x0202a8dc`; M). Set `140` in `0x88e0`: selected. For each byte: write it to `0x88ec`, wait until bit 3 of `0x88e0` is 0 (at most 5 ms), read `0x88ec` for the answer (send 0 to read). Clear bit 8: done.

**Turning on**

- `40` = `06`; `42` = `e0`; `44` = `00`; bit 3 of `58`; bit 4 of `40`; `5a` = `08`; open gate 17; `0x88e0` = `240`; `0x88e4` = 7; `42` with `e0` set; `54` = `01`; bit 5 of `54`. Then selector 0 for the sensors. A program loaded into RAM finds it done. In our library the start of every program does it (`cold.rs`).
- **What turns the camera on** (M, seen 2026-12-25 with our application in the flash, but the alarm: seen with a test program):

**Turning off**

- Wait until POWER is let go, else it starts again. Stop the watchdog. Clear bit 5 of `54`; `44` = `10`; `42` = `e0`; `40` = `02` (M). In this camera's stock firmware: `0x0200c7b4`–`0x0200c840`, which first closes the clock gates and does `54`, `44`, `42`, `40` (F). `0x0200ad7c`, which some of our comments give, is the place in another camera's firmware. With the cable in, the supply may stay and the CPU go on running: the program should then stay dark and wait. The reset button in its hole works when nothing else does.

**The clock**

- A count of seconds in the power chip. The stock firmware counts from the start of 2000. **It goes on while the camera is off** (M: it read 13 June 2000 on a camera never set, after months of power-offs). Ours: [apx/clock.rs](../rust-sdk/apx/src/clock.rs).
- Read `e0`, set `f0` (the setting: emulator only by us; F `0x0202ad00`).
- The chip's memory keeps too: at 0 to 3 a copy of the alarm, at 4 to 7 the mark `RTC` and 0 written when the count was started (without it, take the time as not set), at 8 a mark of the bootstrap's.

**Battery**

- 3.7 V, 1300 mAh by the label. Its level (F `0x020026ec`; ours, [battery.rs](../rust-sdk/jt5295/src/battery.rs), **ran in the emulator only**):
- Millivolts = 2 x (channel 9 x calibration / channel 11) + 20, with the word at `0x1fec` left by the bootstrap.

### camera/flash.md



**What the flash holds**

- 2 MiB, erased by sectors of 4 KiB. The controller: [soc/spi-flash.md](../docs/hardware/soc/spi-flash.md). The chip is a Zbit (`5e4015`) or a Puya (`856015`): same size and commands, and no firmware checks which ([flash-id.md](flash-id.md)).

**Map**

- Highest address on top. Stock firmware, build `20260302V3.6` (F, from the [dump](../dumps/README.md)).
- `0x1f8000` · **settings**: the stock firmware writes them itself
- `0x002200` · `0x07e5ff` · the **application**, 994 sectors of 512 bytes, loaded to `0x02000000`
- `0x000200` · `0x0021ff` · the **bootstrap**; within it, from `0x304`, a table that starts with `SFAT` and gives place and length of resources, the first two the panel's record and the sensors'

**With another program in the flash**

- A camera whose flash was given our application keeps header, bootstrap, settings and album at the same places; the work on it is on the branch `check/flash-boot`.

**Traps**

- Header, bootstrap and application have no checksum that is checked.
- The stock firmware **replaces the whole flash** by a file `DestBin.bin` of a card's root folder at power-on, with no check ([stock-updater.md](stock-updater.md)): never leave one there.

### open-questions.md



**CPU, memory, start**

- Is there an instruction, or a register, that stops the CPU until an interrupt? · none is known, the manual's register for it was not tried ([cpu](../docs/hardware/soc/cpu.md)); the stock firmware waits in loops · Camera: write each bit of SPR `0x4000`, with timer 0 waking the CPU, and time it; measure the current with a USB meter
- What are the registers at power-on, before any program? · only what the ROM leaves, by its code · Camera: a program in the flash that copies them before it writes any; needs the owner's word for the flash. Partly: from the ROM's hidden KiB as in [romprobe](bootrom-hidden.md)
- Does a program stored scrambled start (header flags 7 and 1), from the flash and from a card? · [boot](../docs/hardware/soc/boot.md) · From the flash the code does it, tried in the emulator only. From a card it cannot: the key does not change a card's data ([cardkey.py](bootrom-hidden/cardkey.py), camera). Camera with a flash that can be lost: a scrambled image

**Clocks, power**

- What voltages do the levels of the selectors and of the power chip give? · the stock firmware's values · An open camera and a voltmeter
- Is the alarm still marked pending after it turned the camera on? · the stock firmware clears it at once · Camera: `waketimer` with `cold::alarm_at_start()` shown
- Does the battery's level read right? · read in the firmware, emulator only · Camera: compare with a voltmeter, or with the stock firmware's symbol, over a discharge

**Pins and small peripherals**

- Does the UART receive on this camera, on any free pin? · the stock firmware routes no input · An open camera

**Screen and pictures**

- Does the compositor take other formats than NV21? · the stock driver has no field for one, and the seven unexplained bits tried give none; overlays have 8 bits and a palette · none planned
- How far can the screen's bus clock go? · divider 11 of the stock firmware · Camera: smaller values of `0x887c`, look at the picture

**Capture, JPEG, sound, card, USB**

- Can the second JPEG block be used from our programs? · the stock firmware's registers · Camera: its start sequence, output looked at on the computer
- Which files does the JPEG decoder take: 4:4:4, greyscale, 4096 wide? · 4:2:0 and 4:2:2, up to 2048 x 1536, are what our decoder gives it · Camera: a set of files, compared with a software decoder

**Printer**

- How much does the battery's voltage drop, and does the darkness suffer? · the stock firmware makes pulses longer when it is low · Camera: read channel 9 before and after lines of all black
- Can paper be moved back? · the stock firmware never does · Camera: the phases in reverse order, with the paper held loosely

**Settled lately**

- The BootROM's hidden first KiB, and the order of its sources: [bootrom-hidden.md](bootrom-hidden.md).
- The clock goes on while the camera is off: read on the camera on 2026-12-24.

## Facts shared with the emulator, and where each was read

Checked when the emulator began to judge clocks and pins (`emu/core/src/wiring.rs`).

- **Vector `0x20`.** `bootrom-hidden/history.jsonl`, key `10032c/trace` (2026-12-25 14:33): the `l.mfspr r3,r3,0` at `0x10032c` entered with r3 = `13000001`, then `01000003`, so reading registers 1 and 3: stopped
  with vector `0x20` at `0x100330`, r3 = `65803200`. The sweeps of the same day entered it with r3 = `02130300` and `022d1d00` (registers `0x0300`, `0x1d00`), and `0x1001e0` (`l.mfspr r3,r4,0`) with r4 = `02140400` and
  `022c1c00` (`0x0400`, `0x1c00`): all ran on to the timer's stop (vector `0x50`), r3 = `20` after the `l.ori` at `0x1001e4`, so those two read 0. Registers 0, 1, 2 read `65803200` over USB through a running image
  ([interrupts.md](interrupts.md)), with no word on the vector there.
- **Gates at reset.** In the BootROM the only access to `0x8840`/`0x8844` is `0x105f1c`–`0x105f28` (clears bit 0 of `0x8844`, USB); none in the hidden first KiB (`bootrom-hidden/listing.txt`). The bootstrap writes `0x8840` twice:
  `0x1c8c`–`0x1ca8` clears bit 29 before the ADC, `0x1d68`–`0x1d84` sets `fff1fe00` on its way to switching off; it writes the power bus (`0x03d0`) with bit 17 untouched.
- **Clock gates, an inference.** Why the bits of `0x8840` and `0x8844` are taken to be clock gates and not plain enable bits: the stock routine that opens one is `0x02027730`, called before a peripheral is set up; `0x02027ba8` closes
  27, 26, 31, 25, 29, 24, 30, 7, 22, 20 before the camera goes off, as the bootstrap does (above); the resets are in `0x8880` (`0x0202778c`); the notes on the two other cameras call them so ([gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md), [jpeg.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/jpeg.md),
  [display-dma.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/display-dma.md)). No run on a camera tells the two apart.
- **The PSRAM's type, an inference.** The bootstrap prints `PSRM:` and expects `0d` in bits 4:0 of `0xf844`, the maker's code of AP Memory's PSRAM ([bootstrap.md](bootstrap.md)). Nobody has read the part or the UART.
- **Flash.** BootROM table, `0x10663c`: `8850` 31:28 = 1, `8040` &= ~`c00`, |= `100`. Stock set-up: 31:28 = 3, mask `d00` outputs.
- **`0x8880` bit 3.** Stock `0x0202dc2c` clears and sets bit 3, and nothing calls it (no `l.jal`, no pointer in the flash); `0x0202dea8` (bit 4) is called from `0x0203d928`; `0x02031158` pulses bit 2; `0x0202778c` (any bits) is
  called only from `0x02031930`/`0x02031944`. The emulator sees the stock firmware use the engine with `0x8880` = 4. Our drivers pulse bit 3 (`rust-sdk/jt5295/src/rotate.rs`), and that ran on the camera ([compositor.md](compositor.md)).
- **PA7 and the UART.** The LED device's open, stock `0x020024fc`: `0x0203300c`(bank 0, mask `80`, output, no pull), which sets the bit in `0x8380` (`0x020285f8`) and clears it in `0x8100` (`0x02028568`). `0x8340` is not
  touched after the set-up at `0x02027fcc`. In the emulator this comes 0.9 s after power-on.
- **`0x8110`.** Stock `0x020309f8` with masks `16` and `8` of bank E: PE1–PE4 all set; PE2 is then written through `0x8010` (`0x020301cc`, `0x02030230`), as our driver does (`rust-sdk/jt5295/src/lcd.rs`), seen working on the camera.
- **Free counter.** Stock `0x0202939c`: `0x9900` = 0, `0x9904` = `ffffffff`, `0x9908` = 0, `0x9900` = `42`. `0x020293d0`: `0x9900` = `40`. `0x020293f0` reads `0x9908`.
- **`0x9114` bit 2.** Stock `0x0202c230` onwards and `rust-sdk/jt5295/src/audio/microphone.rs`: bit 31 set, wait for bit 2, acknowledge with `400`, and only then bit 0 of `0x9100` starts the recording.
- **Amplifier byte.** Stock `0x0202bcb8` (called from six places): codec registers 2 = 16, 3 = level & `7fff`, 4 = 7, 2 = 16, then `0x8874` low byte |= `bb` if the level is not 0, else cleared. `0x0202c0c8`: `0x8874` = `2bb` in the
  codec's set-up. `0x0202be90` clears bit 8, `0x0202bed4` sets it (the screen's reset). Our driver does the same but keeps the byte at 0 through the set-up (`rust-sdk/jt5295/src/audio/speaker.rs`, `level`).
  No run with a level above 0 and the byte at 0 was ever made on a camera.
- **Battery reference.** Bootstrap `0x15ac`: `0x1fec` = bits 6:0 of the word at `0x4fa8` + 737, or 800 if they are 0. The camera read has `43` there, so 804.

## Registers

### CPU, caches, storage (`0x0000`–`0x3fff`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `0000`, `0001`, `0002` | – |  | M, G · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `0005`, `0006` | – |  | M, G · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `0011` | – |  | M · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `0018` | R rw, B rw, S rw, P rw |  | M · [interrupts.md](../docs/hardware/soc/interrupts.md), [cpu.md](../docs/hardware/soc/cpu.md) |
| `0020` | R rw, B rw, P r |  | M · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `0030` | P r |  | ? · [exception.rs](../rust-sdk/jt5295/src/exception.rs) |
| `0040` | R rw, B rw, P r |  | M · [bootrom-hidden.md](bootrom-hidden.md) |
| `0050` | B w |  | M, F · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `0400`–`043f` | – |  | M · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `1800` | S rw, P rw |  | F · [cpu.md](../docs/hardware/soc/cpu.md) |
| `1804` | S w | `0x020274c0` | F, I · [cpu.md](../docs/hardware/soc/cpu.md) |
| `1808` | S w, P w | `0x0202733c` | F, ? · [cpu.md](../docs/hardware/soc/cpu.md) |
| `180c` | S w, P w |  | F, I · [cache.rs](../rust-sdk/jt5295/src/cache.rs) |
| `1810` | S w | `0x0202758c` | F, ? · [cpu.md](../docs/hardware/soc/cpu.md) |
| `1814` | S w, P w |  | F, I · [cpu.md](../docs/hardware/soc/cpu.md) |
| `181c` | S w, P w |  | F · [cache.rs](../rust-sdk/jt5295/src/cache.rs) |
| `2000` | S rw, P rw |  | M · [cpu.md](../docs/hardware/soc/cpu.md) |
| `2008` | S w, P w |  | M · [cpu.md](../docs/hardware/soc/cpu.md) |
| `2800` | R rw |  | F, ? · [bootrom-hidden.md](bootrom-hidden.md) |
| `2804` | R rw |  | F, ? · [bootrom-hidden.md](bootrom-hidden.md) |

### Interrupt controller (`0x4800`–`0x4814`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `4800` | R rw, S rw, P rw | `0x02027104` | M · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `4804` | S rw | `0x0202714c` | M · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `480c` | S r |  | M · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `4814` | S rw | `0x020272c4` | F, ? |

### Pins (`0x8000`–`0x8388`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `8000`, `8004`, `8008`, `800c`, `8010` | R rw, B rw, S rw, P rw | `0x020283dc`, `0x020284e4` | M, F · [gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md) |
| `8040`, `8044`, `8048`, `804c`, `8050` | R rw, B rw, S rw, P rw | `0x020281dc` | M, F · [gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md) |
| `8080`, `8084`, `8088`, `808c`, `8090` | R rw, S rw, P rw | `0x02028280` | F · [gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md) |
| `80c0`, `80c4`, `80c8`, `80cc`, `80d0` | S rw, P rw | `0x02028280` | F · [gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md) |
| `8100`, `8104`, `8108`, `810c`, `8110` | R rw, B rw, S rw, P rw | `0x02028568` | F, ? · [gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md) |
| `8140`, `8144`, `8148`, `814c`, `8150` | S rw, P rw | `0x0202834c` | F, ? |
| `8180`, `8184`, `8188`, `818c`, `8190` | S rw | `0x02028684` | F, ? |
| `81c0`, `81c4`, `81c8`, `81cc`, `81d0` | S rw, P rw | `0x02028718` | F, I · [gpio.rs](../rust-sdk/jt5295/src/gpio.rs) |
| `8200`, `8204`, `8208`, `820c`, `8210` | S rw, P rw |  | F, I · [gpio.rs](../rust-sdk/jt5295/src/gpio.rs) |
| `8280`, `8288` | B rw |  | F, ? |
| `8340` | B rw, S rw, P rw | `0x0206a26c` | F · [gpio.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md) |
| `8344` | R rw, S rw, P rw |  | F · [bootrom-hidden.md](bootrom-hidden.md) |
| `8348` | S rw, P rw |  | F, M · [notes.md](sensor/notes.md) |
| `834c`, `8350` | S rw | `0x020287e4`, `0x020332c4` | F, ? |
| `8380`, `8384`, `8388`, `838c`, `8390` | S rw, P rw | `0x020285f8` | F · [gpio.rs](../rust-sdk/jt5295/src/gpio.rs) |
| `83c0` | S rw | `0x02081284` | F |
| `83c4`, `83c8` | S rw | `0x020288d4` | F, ? |
| `83cc` | S rw | `0x02028a04` | F |

### Clocks, supplies, reset, watchdog (`0x8804`–`0x88ec`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `8804` | R r |  | F, I · [bootrom-hidden.md](bootrom-hidden.md) |
| `8808` | R r |  | M, F · [bootrom-hidden.md](bootrom-hidden.md) |
| `880c` | R rw, B w, S rw, P w |  | M, F · [bootrom-hidden.md](bootrom-hidden.md), [watchdog-power.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/watchdog-power.md) |
| `8814` | S rw | `0x02028a9c`, `0x02028c70`, `0x02028d1c` | F, ? |
| `8838` | R rw |  | F, I |
| `8840` | B rw, S rw, P rw | `0x02027730` | F · [cold.rs](../rust-sdk/jt5295/src/cold.rs) |
| `8844` | R rw, S rw, P rw |  | F |
| `8848` | R rw, B rw, S rw, P rw |  | M, F · [bootrom-hidden.md](bootrom-hidden.md) |
| `884c` | R rw, B rw, S rw, P rw |  | M, F · [notes.md](sensor/notes.md) |
| `8850` | R rw, S rw, P rw |  | M, F · [bootrom-hidden.md](bootrom-hidden.md) |
| `8854` | S rw | `0x0202f780`, `0x0203a5f4` | F, ? |
| `8858` | R rw, B w, P rw |  | M, F · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `885c` | R rw, B w, P rw |  | M, F · [interrupts.md](../docs/hardware/soc/interrupts.md) |
| `8860`, `8864` | B w |  | F · [clock.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/clock.md) |
| `8868` | R rw, B rw, S rw, P rw |  | F, M · [cold-start.md](cold-start.md) |
| `886c` | S rw, P rw |  | F, ? · [notes.md](sensor/notes.md) |
| `8870` | S rw, P rw | `0x0202bfd4` | F, ? · [mod.rs](../rust-sdk/jt5295/src/audio/mod.rs) |
| `8874` | S rw, P rw |  | F, M · [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs) |
| `8878` | R rw |  | M, F, ? · [bootrom-hidden.md](bootrom-hidden.md) |
| `887c` | S w, P w |  | F · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `8880` | S rw, P rw | `0x0202778c` | F |
| `8884` | B rw |  | F, I |
| `88dc` | B w |  | F, ? |
| `88e0` | R rw, B rw, S rw, P rw |  | F, M · [pm.rs](../rust-sdk/jt5295/src/pm.rs) |
| `88e4` | S rw, P w | `0x0202aa48` | F · [cold.rs](../rust-sdk/jt5295/src/cold.rs) |
| `88ec` | R rw, B rw, S rw, P rw |  | F, M · [pm.rs](../rust-sdk/jt5295/src/pm.rs) |

### Memory copy (`0x8900`–`0x892c`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `8900`, `8910`, `8920` | R rw, S rw |  | F, M · [cpu.md](../docs/hardware/soc/cpu.md) |
| `8904`, `8914`, `8924` | R w, S w |  | F, M · [cpu.md](../docs/hardware/soc/cpu.md) |
| `8908`, `8918`, `8928` | R w, S w |  | F, M · [cpu.md](../docs/hardware/soc/cpu.md) |
| `890c`, `891c`, `892c` | R w, S w |  | F, M · [cpu.md](../docs/hardware/soc/cpu.md) |

### Time stamp block and rotation engine (`0x8980`–`0x89a8`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `8980` | S rw | `0x0202d834`, `0x0202d8b0` | F, ? |
| `8984` | S w |  | F, ? |
| `8988` | S w |  | F, ? |
| `898c` | S rw, P rw | `0x0202dc5c` | F, M · [chip.rs](../rust-sdk/compositor/src/chip.rs) |
| `8990`, `8994` | S rw |  | F |
| `8998`, `899c` | S w |  | F |
| `89a0` | S w |  | F |
| `89a4` | S w |  | F |
| `89a8` | S rw |  | F |

### Flash SPI (`0x9000`–`0x900c`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9000` | R rw, S rw, P rw |  | M, F · [bootrom-hidden.md](bootrom-hidden.md) |
| `9004`, `9008` | R rw, S w |  | F, ? · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `900c` | R rw, S rw, P rw |  | F · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |

### Second SPI and parallel output (`0x9010`–`0x903c`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9010` | R rw, S rw |  | F · [bootrom-hidden.md](bootrom-hidden.md) |
| `9014` | R rw, S rw |  | F |
| `9018` | R w, S w |  | F |
| `901c` | R w, S w |  | F |
| `9020` | R w, S w |  | F |
| `9024` | S rw |  | F |
| `9028` | S rw |  | F |
| `902c` | S w |  | F |
| `9030` | S rw |  | F |
| `9034` | S r |  | F |
| `9038` | S w |  | F |
| `903c` | S w |  | F |

### UART and I2C (`0x9080`–`0x90e0`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9080` | B rw, S rw, P rw |  | F · [console.rs](../rust-sdk/jt5295/src/console.rs) |
| `9084` | B w, S w, P rw |  | M, F · [console.rs](../rust-sdk/jt5295/src/console.rs) |
| `9088` | R rw, B w, S rw, P w |  | F · [console.rs](../rust-sdk/jt5295/src/console.rs) |
| `908c` | R rw, B rw, S rw, P rw |  | F · [console.rs](../rust-sdk/jt5295/src/console.rs) |
| `9090` | S w, P w |  | F, M · [sensor.rs](../rust-sdk/apx/src/sensor.rs) |
| `9094` | S rw, P rw |  | F, M · [sensor.rs](../rust-sdk/apx/src/sensor.rs) |
| `9098` | S r, P r |  | F, M · [sensor.rs](../rust-sdk/apx/src/sensor.rs) |
| `909c` | S w, P w |  | F, M · [sensor.rs](../rust-sdk/apx/src/sensor.rs) |
| `90a0` | S rw, P rw |  | F, M · [sensor.rs](../rust-sdk/apx/src/sensor.rs) |
| `90a4` | S r |  | F, M · [sensor.rs](../rust-sdk/apx/src/sensor.rs) |
| `90cc` | S w |  | F |
| `90d0` | S rw |  | F |
| `90d4` | S r |  | F |
| `90d8` | S w |  | F |
| `90dc` | S rw |  | F |
| `90e0` | S r |  | F |

### Sound and ADC (`0x9100`–`0x9178`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9100` | S rw, P rw |  | F, M · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9104` | S w, P w |  | F, ? · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9108` | S w, P w |  | F, M · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `910c` | S w, P w |  | F, M · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9110` | S w, P w |  | F, I · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9114` | S rw, P rw |  | F, M · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9118` | S rw, P rw |  | F, I · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `911c` | S w, P w |  | F, ? · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9120` | S w, P w |  | F, ? · [microphone.rs](../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9140` | S w, P w |  | F · [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9144` | S w, P w |  | F, M · [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9148` | S w, P w |  | F, M · [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs) |
| `914c` | S rw, P w |  | F, M · [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9150` | S r, P r | `0x0202baf0` | F, M · [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9158` | S w, P rw |  | F, M · [speaker.rs](../rust-sdk/jt5295/src/audio/speaker.rs) |
| `915c` | S rw, P w |  | F, M · [mod.rs](../rust-sdk/jt5295/src/audio/mod.rs) |
| `9160` | S r, P r |  | F, M · [mod.rs](../rust-sdk/jt5295/src/audio/mod.rs) |
| `9170` | B rw, S rw, P rw |  | M, F · [adc.rs](../rust-sdk/jt5295/src/adc.rs) |
| `9174` | B w, S w, P w |  | F · [adc.rs](../rust-sdk/jt5295/src/adc.rs) |
| `9178` | B r, S r, P r |  | M · [adc.rs](../rust-sdk/jt5295/src/adc.rs) |

### Flash SPI, DMA (`0x9244`–`0x927c`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9244` | R rw, S w, P w |  | F, M · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `9248` | R r, S rw, P w |  | F, M · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `924c` | R w, S w, P w | `0x02029e74` | F · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `9250` | R rw, S rw, P w |  | F, M · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `9254` | R w, S w, P w |  | F, M · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `9258` | R w, S w, P w |  | F, M · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `925c` | R w, S w, P w |  | F, ? · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `9260` | R rw, S w, P w |  | F, ? · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `9264` | R w, S w, P w |  | M · [bootrom-hidden.md](bootrom-hidden.md) |
| `9268` | R rw, S w, P w |  | M · [bootrom-hidden.md](bootrom-hidden.md) |
| `926c`, `9270` | R w, S w, P w |  | F, ? · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |
| `9274`, `9278`, `927c` | R w, S w |  | F, ? · [flash.rs](../rust-sdk/jt5295/src/flash.rs) |

### Order of access to the RAM chip (`0x9280`–`0x92e0`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9280` | S rw, P rw | `0x02027eb8` | F, ? · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `92a4`, `92b4`, `92b8`, `92c0`, `92c4`, `92c8`, `92cc`, `92d0`, `92d4`, `92d8`, `92dc`, `92e0` | S w | `0x02027c68` | F, ? |

### Timers (`0x9800`–`0x983c`, `0x98a8`–`0x98b4`, `0x9900`–`0x9908`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9800`, `9810`, `9820`, `9830` | R rw, B rw, S rw, P r |  | M, F · [interrupts.md](../docs/hardware/soc/interrupts.md), [clock.rs](../rust-sdk/jt5295/src/clock.rs) |
| `9804`, `9814`, `9824`, `9834` | R rw, B rw, S w, P r |  | M · [cpu.md](../docs/hardware/soc/cpu.md) |
| `9808`, `9818`, `9828`, `9838` | R w, B w, S w, P r |  | M, F · [clock.rs](../rust-sdk/jt5295/src/clock.rs) |
| `980c`, `981c`, `982c`, `983c` | S w | `0x02029428` | F |
| `98a8`, `98ac`, `98b0`, `98b4` | S rw |  | F |
| `9900` | S w | `0x0202939c` | F |
| `9904` | S w |  | F |
| `9908` | S rw |  | F, I |

### USB transceiver and packets (`0x9840`–`0x9870`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9840` | R rw, S rw, P rw | `0x0202cee8` | F, ? · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `9844` | S w, P rw |  | O, F · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `984c` | R w, S w, P w |  | F, O · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `9850`, `9858`, `9860`, `9868` | R w, S w |  | F, O · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `9854` | R w, S w, P w |  | F, O · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `9870` | R rw, P rw |  | F, ? · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |

### SD card (`0x9880`–`0x989c`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `9880` | R rw, S rw, P rw |  | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `9884` | R w, S rw, P rw |  | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `9888` | R w, S w, P w | `0x0205c4bc` | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `988c` | R w, S w, P w |  | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `9890` | R w, S w, P w |  | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `9894` | R w, S w, P w |  | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `9898` | R rw, S w, P w |  | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |
| `989c` | R rw, S rw, P rw |  | F, M · [sd.rs](../rust-sdk/jt5295/src/sd.rs) |

### Memory chip set-up and factory words (`0x98c0`–`0x98cc`, `0x9940`–`0x9948`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `98c0` | R rw |  | F, I |
| `98c4` | R rw |  | F, ? |
| `98c8` | R w |  | F, ? |
| `98cc` | R w |  | F, ? |
| `9940` | R rw |  | F, I · [bootrom-hidden.md](bootrom-hidden.md) |
| `9944` | R rw |  | F, I · [bootrom-hidden.md](bootrom-hidden.md) |
| `9948` | R w |  | F, I · [bootrom-hidden.md](bootrom-hidden.md) |

### USB controller (`0xa000`–`0xa180`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `a000` | S w, P w |  | O, F · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a004` | R rw, S w, P rw |  | M, F · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a008` | S r, P r |  | O, F · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a010` | P r |  | O, F · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a018`, `a01c` | S rw, P rw |  | F, G · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a020`, `a024` | S w, P rw |  | F, G · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a028` | S r, P r |  | F, G · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a02c` | S rw, P w |  | F, G · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a038` | S rw, P w |  | F, O · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a03c` | S w |  | F, G |
| `a040`, `a044` | S w, P w |  | F, O · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a048` | S rw, P rw |  | F, O · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a04c` | S w, P rw |  | F, O · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a050`, `a054` | S w, P w |  | F, O · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a058` | S rw, P rw |  | F, O · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a05c` | S w, P w |  | F, G · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a060`, `a064` | S r, P r |  | F, O · [usb-musb.md](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md) |
| `a080` | – |  | O · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `a180` | S w | `0x0202cec0` | F, G, ? |

### Screen controller (`0xa800`–`0xa86c`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `a800` | S rw, P rw |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a804` | S rw, P rw |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a808` | S w, P w |  | F · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a80c` | S w, P w | `0x02030450` | F, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a810` | S rw, P w |  | F, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a814`, `a818`, `a81c`, `a820`, `a824`, `a828`, `a82c`, `a830`, `a834`, `a838` | S w | `0x0203059c` | F, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a840`, `a844` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a848`, `a84c` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a854` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a858` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a85c` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a860`, `a864` | S w |  | F, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `a868`, `a86c` | S w, P w |  | F, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |

### Sensor input (`0xb000`–`0xb1e8`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `b000` | S rw, P rw |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b004` | S rw, P rw | `0x0202e1d4` | F · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b008` | S rw, P rw |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b00c` | S rw, P rw |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b014` | S rw, P rw |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b018` | S rw, P rw |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b01c` | S w, P w |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b020`, `b024` | S w | `0x0202f864` | F |
| `b028`, `b02c` | S w | `0x0202fcac` | F |
| `b030`, `b034` | S w, P w |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b038`, `b03c` | S w | `0x0202fe10` | F, ? |
| `b040`, `b044`, `b048`, `b04c` | S w | `0x0202f310` | F |
| `b050`, `b054`, `b058`, `b05c` | S w | `0x0202f29c` | F |
| `b060`, `b064` | S w, P w |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b068` | S w, P w |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b070` | S w | `0x0202f808` | F, ? |
| `b180` | S w, P w |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b184`, `b188` | S w, P w |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |
| `b18c`–`b1e8` | S w |  | F, M · [capture.rs](../rust-sdk/apx/src/capture.rs) |

### Second JPEG block (`0xb800`–`0xb954`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `b800` | S rw, P w |  | F |
| `b80c` | S w |  | F |
| `b810`, `b814` | S w |  | F |
| `b818` | S r |  | F, I |
| `b81c` | S r |  | F, I |
| `b820`, `b824` | S w |  | F |
| `b830` | S w |  | F, I |
| `b83c` | S rw |  | F |
| `b840` | S r |  | F |
| `b850`, `b854`, `b858`, `b85c`, `b860`, `b864`, `b868`, `b86c`, `b870`, `b874` | S rw |  | F, I |
| `b878` | S w |  | F |
| `b87c`, `b880` | S w |  | F |
| `b884`–`b8a0`, `b8c4`–`b940` | S w, P w |  | F |
| `b8a4` | S w |  | F, I |
| `b8b0` | S rw |  | F |
| `b94c`, `b950`, `b954` | S w |  | F, I |

### JPEG block (`0xc000`–`0xc148`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `c000` | S rw, P rw |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c004` | S rw, P w |  | F, ? · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c008` | S r |  | F, ? |
| `c00c` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c010`, `c014` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c018` | S r |  | F |
| `c01c` | S r, P r |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c020`, `c024` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c028` | S rw, P w |  | F · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c02c` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c030` | S rw, P w |  | F, ? · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c034` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c038` | S r |  | F, ? |
| `c03c` | S rw, P w |  | F · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c040` | S r, P r |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c044`, `c048` | S r |  | F, ? |
| `c04c` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c050` | S rw |  | F, I |
| `c054`, `c058`, `c05c` | S rw |  | F |
| `c060`, `c064`, `c068` | S rw |  | F |
| `c06c`, `c070`, `c074` | S rw |  | F |
| `c078` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c07c`, `c080` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c084`–`c0a0`, `c0c4`–`c140` | S w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c0a4` | S rw, P w |  | F, I · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c0a8`, `c0ac` | S r |  | F, I |
| `c0b0` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c0b4` | S r |  | F, ? |
| `c0b8`, `c0bc` | S rw |  | F, ? |
| `c0c0` | S rw, P w |  | F, M · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |
| `c144` | S rw |  | F, ? |
| `c148` | S rw, P w |  | F, ? · [hw.rs](../rust-sdk/apx/src/jpeg/hw.rs) |

### Compositor (`0xc800`–`0xc92c`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `c800` | S rw, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c804`, `c808` | S w, P w |  | F, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c80c` | S rw, P rw |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c810` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c814` | S w, P w |  | F · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c818` | S rw, P w |  | F, M, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c81c` | S w, P w | `0x0202e408` | F, ? · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c820` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c824` | S w, P w |  | F · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c828`, `c830` | S rw, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c82c`, `c834` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c838` | S w, P w |  | F, I · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c83c`, `c840`, `c844`, `c848` | S rw |  | F |
| `c84c`, `c850`, `c854`, `c858` | S rw |  | F |
| `c85c` | S rw |  | F, ? |
| `c860` | S w |  | F |
| `c864`, `c868` | S w |  | F, ? |
| `c86c`, `c870`, `c874`, `c878` | S w |  | F, I |
| `c87c` | S r |  | F, ? |
| `c880`–`c91c` | S w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c920`, `c924` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |
| `c928`, `c92c` | S w, P w |  | F, M · [lcd.rs](../rust-sdk/jt5295/src/lcd.rs) |

### Block at `0xd000`

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `d000` | S w |  | F |
| `d004` | S rw |  | F |
| `d008` | S w |  | F |
| `d00c` | S r |  | F |
| `d010` | S w |  | F |
| `d014` | S rw |  | F |
| `d018` | S rw |  | F |

### Second USB controller (`0xd800`–`0xd850`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `d800` | R rw, P w |  | F, ? · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `d804` | R rw, S rw, P rw |  | F, ? · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `d808` | R w, P w |  | F, ? · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `d80c` | R rw, P rw |  | F, ? · [core.rs](../rust-sdk/jt5295/src/usb/core.rs) |
| `d810` | R w |  | F, I, ? |
| `d818`, `d81c`, `d820` | R w |  | F, ? |
| `d834` | R r |  | F, ? |
| `d840` | R rw, S rw, P rw | `0x0202d44c` | F, I |
| `d844` | R r, S r |  | F, I |
| `d848`, `d84c` | R w, S w |  | F, I |
| `d850` | R w, S w |  | F, I |

### RAM chip controller (`0xf800`–`0xf8ac`)

| Register | Used by | Places in the stock firmware | Known, and where from |
|---|---|---|---|
| `f800`, `f804`, `f810` | B w |  | F, ? |
| `f818` | B rw |  | F, ? |
| `f81c` | B rw |  | F, I |
| `f820`, `f828`, `f82c`, `f830`, `f834`, `f838`, `f83c` | B w |  | F, ? |
| `f840`, `f844`, `f848` | B r |  | F, ? |
| `f858`, `f85c` | B w |  | F, ? |
| `f860` | B r |  | F, ? |
| `f864`, `f868`, `f86c`, `f870`, `f874`, `f878`, `f87c`, `f880`, `f884`, `f888`, `f88c`, `f890`, `f894` | B w |  | F, ? |
| `f898` | B r |  | F, I |
| `f8a4` | B w |  | F, ? |
| `f8ac` | B rw |  | F, ? |
