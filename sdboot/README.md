# Starting our images from the memory card

Goal (owner, 2026-12-21): put an image on the camera's memory card (for example from an iPhone, through the camera's own
mass-storage mode or a card reader) and have the camera run it, with no computer. Started in a cloud session; **nothing here
has run on the camera** and **nothing has been written to its flash**.

## What already exists (in `appotech-sdk`, written for the Action Vision and the Silvergear)

| Piece | Where | State elsewhere |
|---|---|---|
| `.apx`: one file holding a build's manifest, windows and segments, with CRCs | `tools/pack_app.py` | |
| `apx_app_launch(path)`: loads an `.apx` from the card over the running image (staging below 0x02080000, a trampoline at 0x0207f000) and starts it as after a USB launch | `src/app_launch.c`, `src/app_launch_tramp.S`, `include/appotech/app_launch.h` | |
| `sd-boot`: a launcher listing `0:/APPS/*.APX`; UP/DOWN choose, SHUTTER or M starts; `0:/APPS/AUTOBOOT.TXT` naming a file starts it after 3 s unless a key is pressed | `examples/sd-boot/main.c` | |
| SD driver and FatFs, one data line on this board (`APX_SD_BUS_WIDTH_MAX 1` in `boards/vision-211646/board.h`) | `src/sd.c`, `src/fatfs_diskio.c` | SD mounted on the Action Vision and the Silvergear |
| Flash images for the BootROM (`spi_image.py`), installing them, recovery without a programmer (`apxtool rom-rescue`, a forced BootROM entry by shorting the flash lines while plugging in), SHUTTER held at power-on handing over to the BootROM loader | `tools/spi_image.py`, `research/spi-boot-recovery.md`, `research/spi-flash-map.md` | All done on the Action Vision (same flash chip `5e4015`, same power path as this camera) |

**Four-bit SD must stay off here**: its extra data lines are PA3, PE10 and PE11, the printer's motor phases on this board (as on the
Silvergear, `research/sd.md`). The board file already says one bit; keep it so.

## Step 1: the launcher from RAM (no flash; ready for the camera)

Built here for `vision-211646` (`make BOARD=vision-211646 EXAMPLE=sd-boot` in `appotech-sdk`, build `04b2fd8fa2bff290`, the files in
`sdboot/build/`). In `emu-rs` with photo-print's stock-like start state it draws its menu upright ("NO SD CARD" without a card), and the only pin registers it changes besides the screen's PE2 are bank A bits 0..2 (PA0..PA2: pull-up and peripheral
function, the one-bit SD pins) and bit 16 of the pin mux `0x8344`. No printer pin, no PE15. `SD-PINS.md` compares the SD driver's
writes with this camera's own firmware: the same registers and bits, except that the SDK made PA1 an output where stock makes it an
input. `appotech-sdk-sd-pins.patch` makes the SDK follow stock on this board (`APX_SD_PA1_INPUT` in `boards/vision-211646/board.h`,
checked in the emulator's write trace) and makes the board file refuse a four-bit build outright; the launcher in `build/` was built
with it. It is now in the SDK fork (branch `vision-211646`, commit `a396dfd`, 2026-12-21); a rebuild there gives the same SD pin writes
in the emulator's trace (PA0..PA2 to the controller, PA2 an output, PA1 an input).

In the emulator with a card (`emu-rs`'s invented SD card model, `--sd`; a FAT32 image made by `emu-rs/tools/mkfat32.py`): the menu
lists `PD1000.APX`, SHUTTER starts it and the game runs (sensor, viewfinder); `AUTOBOOT.TXT` starts it by itself after 3 s; the SDK's
`sd-write-test` passes all its steps on the model. To repeat it:

```sh
python3 emu-rs/tools/mkfat32.py /tmp/card.img APPS/PD1000.APX=rust-sdk/pd1000/build/PD1000.APX      # APPS/AUTOBOOT.TXT=@PD1000.APX for the autoboot
VPCEMU_TIMER3=1 VPCEMU_ADC1=812 VPCEMU_PAPER=present VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_TE_MS=16.7 \
VPCEMU_SPR=8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9090=0000008f,9094=00000080 \
  emu-rs/target/release/vpcemu-rs run sdboot/build/sd-boot.manifest.json --sd /tmp/card.img --seconds 12 --key 3:SHUTTER:0.2 --shot 11:/tmp/game.png -v
```

On the camera (owner, from the Mac; RAM only, gone at power-off):

1. Copy `rust-sdk/pd1000/build/PD1000.APX` (pd1000, build `4edc72e47faaf1ed` for the run below; the file now holds `be65184b73a4f3ee`, not yet run on the camera, packed with `pack_app.py`) into a folder `APPS` on the 2 GB FAT32 card
   (the owner's data stays as it is; the launcher only reads).
2. `.venv/bin/python tools/ramlaunch.py sdboot/build/SDBOOT.APX`.
3. The screen lists `PD1000.APX`; SHUTTER starts it. Expect the game as when launched over USB.
4. Optional: `APPS/AUTOBOOT.TXT` containing `PD1000.APX` starts it after 3 s.

**Done on the camera, 2026-12-21 about 12:32** (owner; `logs/sdboot-20261221-123202.log`): `APPS/PD1000.APX` copied onto the 2 GB
card (nothing else on it changed), the card unmounted, the launcher sent with `ramlaunch.py` (build `04b2fd8fa2bff290`, answering at
144 MHz). Its log: `sd-boot: 0:/APPS/PD1000.APX ok`. SHUTTER started the game (owner: "the game runs from the card"; `apxd info`
then reported pd1000's build `4edc72e47faaf1ed`), and it printed a 500-line receipt (32000 strobes, longest 120 units, PB6 on
11.1 s, thermistor 856 at the start, paper 0). So the one-bit SD path, FatFs and `apx_app_launch` replacing a running image all work
on this board. `AUTOBOOT.TXT` was not tried on the camera.
From the iPhone already at this step: copy `.APX` files onto the card (with the camera in mass-storage mode, or a card reader), then
launch `sd-boot` from the Mac once per power-on.

## Step 2: starting the launcher at power-on (needs the flash: owner's go-ahead each time)

Two ways. The first is simpler, the second keeps the camera's own firmware.

**A. Replace the stock firmware by the launcher.** `spi_image.py` packs `sd-boot` into a flash image on top of
`dumps/stock-flash.bin`, `apxtool debug flash install` writes the sectors that differ. The camera then always starts the launcher;
taking photos with the stock firmware is gone until `dumps/stock-flash.bin` is written back. Everything this needs has run on the
Action Vision (boot, USB, recovery); nothing of it on this camera.

**B. A small hook in front of the stock firmware.** The BootROM loads one contiguous block, the one the 512-byte header in sector 0
names (here: sector `0x11`, `0x3e2` sectors, to `0x02000000`, the stock application, which fills `0x2200..0x7e5d8` with no spare room).
A hook stored elsewhere and named by the header would:
- with no key held: load the stock application from `0x2200` to `0x02000000` exactly as the BootROM does and enter it, touching as
  little as possible (the stock firmware then runs as today, assets and settings in place);
- with a key held (say PRINT): mount the card and start `0:/APPS/BOOT.APX` (the launcher) or the file in `AUTOBOOT.TXT`.

Flash changes would be the header (sector 0) and the hook's sectors only; restoring is writing those back from `dumps/stock-flash.bin`.
Open points before B can be designed:
- space: the stock flash is nearly full (assets up to about `0x1f0000`); erased 4 KiB sectors exist only at `0x148000` (16 KiB),
  `0x161000` (12), `0x17a000` (20) and `0x1fa000` (24). Whether the stock firmware writes there (settings, photos: the Action Vision
  keeps photos in flash at `0x1ba000`) is **not established**; read the stock flash writer's callers in `re/stock-211646.dis` first;
- the hook must fit there, so it cannot carry FatFs and the SD driver (about 20 to 30 KB) unless it loads the launcher in a second stage;
- what state the BootROM and the vendor bootstrap leave for the application (caches, PLL, watchdog: `research/spi-boot-recovery.md`
  lists what the SDK learnt on the Action Vision) and what the stock application then expects.
`emu-rs stock` boots `dumps/stock-flash.bin` from the BootROM to the stock main loop, so a patched image can be tried there first,
both with and without the key.

### B, as built: `hook/` (2026-12-21, emulator only; nothing written to the camera's flash)

**The flash is full, except where the stock firmware never writes.** Established from the dump and the code:

| Flash | What | How established |
|---|---|---|
| `0x000000..0x0021ff` | header (`BLDR`, load address +0x20, start sector +0x24, count +0x28) and the vendor bootstrap, which calls the application through `l.movhi r2 / l.ori r2` at `0x528` (`0x02000418`) then `l.jalr r2` | dump, disassembly of the bootstrap |
| `0x002200..0x07e5d8` | the stock application, filling its load block | dump |
| `0x07e600..0x07fa00` | panel record, init tables, sensor tables, more configuration | dump (`SFAT` at `0x304` points at the first two) |
| `0x07fa00..0x1f7d60` | 77 assets (JPEG, BMP, WAV...) packed end to end; directory of (offset, length) at `0x7fa00`. The erased stretches at `0x148000`, `0x161000`, `0x17a000` are white pixels of asset 42, the main menu's 320 x 240 24-bit BMP | dump |
| `0x1f8000` | settings (one sector, rewritten on save, `0x20030d0`) | code: start and length of the data area at RAM `0x02082e84`, read from the emulator's stock boot |
| `0x1f9000` | index of a flash photo album (`0x2037438..0x2037960`: 80 KiB slots, photo numbers to 9999) | code |
| `0x1fa000..0x1fffff` | the album's slots: **room for no photo** here (24 KiB < 80 KiB, so its capacity is 0), and its store routine `0x02037458` has no caller and no stored pointer: **never written** | code, every jump and branch of the application scanned |

**`DestBin.bin`**: at every boot the stock firmware looks for this file in the card's root and, if it is there, **erases the whole
chip** (command `C7`) and programs the file from flash offset 0, header last, with no check at all (an empty file erases everything).
Never put a file of that name on a card. Details: `STOCK-UPDATER.md` (static analysis by a sub-agent; the name, the call at boot
`0x02000438` and the `C7` erase checked again by hand).

**The hook** (`hook/`, 16.7 KB, at flash `0x1fa000`, loaded by the BootROM to `0x02180000`):
- the header and the bootstrap's call point at it; it saves every register the bootstrap gives;
- **a card with `0:/APPS/BOOT.APX`** (valid, for this board, with a cold-boot entry: `hook/pack_boot.py`): read whole into RAM below
  `0x02080000`, checked (header CRC, board, segment CRCs, windows), then a small trampoline at `0x0207f000` clears the image's windows,
  copies its segments, restores the registers and enters it at its `apx_spi_entry`, so the SDK runs its cold-boot preparation;
- **anything else** (no card, no file, a file refused for any reason): the SD controller and pins put back as found, the stock
  application read from `0x2200` to `0x02000000` with the BootROM's own DMA block sequence (BootROM `0x104ca0`), registers restored,
  `0x02000418` entered exactly as the bootstrap would;
- SD with the SDK driver (one bit, PA1 as stock) and FatFs read only; `apx_ticks` from the 32 kHz counter the bootstrap starts
  (`0x9800 = 0x701`, seen from the hook), which also advances on its own so that every wait ends.

`BOOT.APX` must be an SDK image built with the SDK's cold-boot code: the launcher (`examples/sd-boot`) is one; our Rust images and
photo-print deliberately leave that code out (the flash driver comes with it) and panic if entered cold. So the arrangement is
**BootROM -> hook -> `BOOT.APX` = the launcher -> any `.APX`** (started the usual way, as in step 1).

**Rehearsed in `emu-rs`** (stock mode: the real BootROM, the vendor bootstrap, the patched dump; needs `--bootrom`):
- a card with the launcher as `BOOT.APX` and pd1000 beside it: the launcher's menu after the cold boot, DOWN and SHUTTER, pd1000
  runs (viewfinder, sensor, first frame 59 ms after capture on);
- a card without `BOOT.APX`: the stock firmware starts 8 ms later than in a plain boot, and its first 1,326 register writes (its
  whole set-up, about 0.5 s) are identical to a plain boot's, register and value; the first difference is a timer interrupt landing
  one write later (the 8 ms shift), so the stock application was loaded correctly and found the state it expects;
- no card: the same, but 1.45 s later: the emulator's no-card SD model answers commands (bit 16) where the SDK driver expects
  bit 19 for "no reply", so the driver's 1 s card-ready loop runs out. To fix in the emulator (evidence: `research/sd.md`); on the
  camera the real timing is unknown;
- when first done, these runs needed a temporary emulator patch. The "sd boot" session reports it repeated them on 2026-12-22 without
  the patch, on the emulator merged as `1d6d5aa`: the launcher with `BOOT.APX` on the card, the stock menu with a card without it and with no card.

**Before the camera** (each step needs the owner): a flash writer for this camera (none exists here yet: `tools/camdump.py`'s reader
refuses writes on purpose); writing order sector `0x1fa000..0x1fe000` first, verified, sector 0 last; a fresh dump first (settings);
the real no-card boot delay; recovery practised (below).

**Recovery, whichever way:** the SDK's `debug bootrom` / SHUTTER-held entry into the BootROM loader works only while our code runs;
the hardware entry (short the flash lines while plugging USB in, `apxtool rom-rescue`) needs the camera opened. Read
`research/spi-boot-recovery.md` before the first write, and keep `dumps/stock-flash.bin` (sha256 `10a80f9b…987c`) as the restore image.

## The programs as `.APX` files

`make` in each program's folder also makes its `.APX` file in `build/`: `PREVIEW`, `PHOTO`, `IRQTESTS`, `CPUTESTS` (`c-programs/`), `HELLO`
(`rust-sdk/example`), `DEMO`, `PREVIEWR` (`preview-rs`), `KEYS` (`keymeasure`), `DEVICES`, `PD1000`, `DRIVE` (`rust-sdk/`) and `DOOM` (in the
submodule's `firmware/build/vision-211646/`). Those of the Rust programs whose builds are in Git are there too. The launcher lists the
first 12 files it finds. All twelve were started from the launcher in the emulator on 2026-12-23; on the camera only `PD1000.APX` has been.

`DOOM.APX` contains the game data, compressed; it is in Git as `doom/image/DOOM.APX`. After a change of the image, this remakes it with
Python alone, downloading the data (checksum verified):

```sh
python3 Action_Digital_Kids_Camera_DOOM/tools/pack_apx.py doom/image/doom.manifest.json --output doom/image/DOOM.APX
```

## Files

| Path | What |
|---|---|
| `build/sd-boot.elf`, `.manifest.json`, segments | the launcher for this board (step 1) |
| `build/SDBOOT.APX` | the same as one file, for `tools/ramlaunch.py` |
| `SD-PINS.md` | the SD driver's register writes against the stock firmware's (static analysis) |
| `appotech-sdk-sd-pins.patch` | the SDK change above, to apply to the fork |
