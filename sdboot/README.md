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
`sdboot/build/`). In `emu-rs` with printer5's stock-like start state it draws its menu upright ("NO SD CARD" without a card), and the only pin registers it changes besides the screen's PE2 are bank A bits 0..2 (PA0..PA2: pull-up and peripheral
function, the one-bit SD pins) and bit 16 of the pin mux `0x8344`. No printer pin, no PE15. `SD-PINS.md` compares the SD driver's
writes with this camera's own firmware: the same registers and bits, except that the SDK made PA1 an output where stock makes it an
input. `appotech-sdk-sd-pins.patch` makes the SDK follow stock on this board (`APX_SD_PA1_INPUT` in `boards/vision-211646/board.h`,
checked in the emulator's write trace) and makes the board file refuse a four-bit build outright; the launcher in `build/` was built
with it. **Apply it to the SDK fork** (`cd appotech-sdk && git am ../sdboot/appotech-sdk-sd-pins.patch`, then push its branch
`vision-211646` and record the new submodule commit): the cloud session that wrote it could not push to the fork. The DOOM port's older SDK copy is unchanged (it does
not use the card on this camera).

In the emulator with a card (`emu-rs`'s invented SD card model, `--sd`; a FAT32 image made by `emu-rs/tools/mkfat32.py`): the menu
lists `PD1000.APX`, SHUTTER starts it and the game runs (sensor, viewfinder); `AUTOBOOT.TXT` starts it by itself after 3 s; the SDK's
`sd-write-test` passes all its steps on the model. To repeat it:

```sh
python3 emu-rs/tools/mkfat32.py /tmp/card.img APPS/PD1000.APX=sdboot/build/PD1000.APX      # APPS/AUTOBOOT.TXT=@PD1000.APX for the autoboot
VPCEMU_TIMER3=1 VPCEMU_ADC1=812 VPCEMU_PAPER=present VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_TE_MS=16.7 \
VPCEMU_SPR=8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9090=0000008f,9094=00000080 \
  emu-rs/target/release/vpcemu-rs run sdboot/build/sd-boot.manifest.json --sd /tmp/card.img --seconds 12 --key 3:SHUTTER:0.2 --shot 11:/tmp/game.png -v
```

On the camera (owner, from the Mac; RAM only, gone at power-off):

1. Copy `sdboot/build/PD1000.APX` (pd1000, build `4edc72e47faaf1ed`, packed with `pack_app.py`) into a folder `APPS` on the 2 GB FAT32 card
   (the owner's data stays as it is; the launcher only reads).
2. `.venv/bin/python tools/ramlaunch.py sdboot/build/sd-boot.manifest.json`.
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
  keeps photos in flash at `0x1ba000`) is **not established**; read the stock flash writer's callers in `re/mine.dis` first;
- the hook must fit there, so it cannot carry FatFs and the SD driver (about 20 to 30 KB) unless it loads the launcher in a second stage;
- what state the BootROM and the vendor bootstrap leave for the application (caches, PLL, watchdog: `research/spi-boot-recovery.md`
  lists what the SDK learnt on the Action Vision) and what the stock application then expects.
`emu-rs stock` boots `dumps/stock-flash.bin` from the BootROM to the stock main loop, so a patched image can be tried there first,
both with and without the key.

**Recovery, whichever way:** the SDK's `debug bootrom` / SHUTTER-held entry into the BootROM loader works only while our code runs;
the hardware entry (short the flash lines while plugging USB in, `apxtool rom-rescue`) needs the camera opened. Read
`research/spi-boot-recovery.md` before the first write, and keep `dumps/stock-flash.bin` (sha256 `10a80f9b…987c`) as the restore image.

## Files

| Path | What |
|---|---|
| `build/sd-boot.elf`, `.manifest.json`, segments | the launcher for this board (step 1) |
| `build/PD1000.APX` | pd1000 packed for the card |
| `SD-PINS.md` | the SD driver's register writes against the stock firmware's (static analysis) |
| `appotech-sdk-sd-pins.patch` | the SDK change above, to apply to the fork |
