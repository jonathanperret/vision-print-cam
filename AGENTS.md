# Vision Print Camera 211646: firmware work

A kids' camera with a built-in thermal printer, sold by Action as "Vision instant camera en printer"
(article 3222538; label: "Print Camera, Model No. 211646", Vision Products, Apeldoorn). The goal is to
run our own code on it, starting with DOOM loaded into RAM over USB.

Everything below was read from the device or from its firmware dump unless marked **unverified**.
Keep it that way: when you add a fact, say how it was established.

## Rules

- **Nothing is written to the camera's flash without the owner's explicit go-ahead**, each time. So far
  nothing has been. A RAM launch disappears at power-off; a flash write does not.
- **Take pins and timings from this camera's own firmware**, not from the other boards. Do not launch
  the Vision or Silvergear builds on it "to see": this board has a print head and a motor, and a wrong
  pin assignment could energise them.
- **Do not interrupt a USB session with the loader half-way**, and do not unplug during one. A power
  cycle (unplug, off, on) has always brought the stock firmware back.
- `dumps/stock-flash.bin` is in Git and public since 2026-12-20, on the owner's decision; checked before: its 38 JPEGs are all firmware artwork, no photos. A dump of the flash taken after photos were stored on it may hold them: look before committing a new one.
- The only memory card used so far is a 2 GB FAT32 card whose contents are backed up in
  `~/Backups/DSTT-sd-card-2026-12-20`. Treat any card in the camera as the owner's data.

## Hardware

| | |
|---|---|
| SoC | AppoTech/Buildwin JT5295 (AX3295B family), OpenRISC, little endian, no branch delay slots. On-chip BootROM is byte-identical to the published one (`dumps/bootrom.bin`, sha256 `f5b68ff4…0e39`) |
| Flash | 2 MiB SPI NOR, JEDEC `5e4015` (same chip as the Action Vision) |
| Screen | **NV3030B**, 240 x 320 native, 8-bit MCU bus, RGB565. Panel record at flash `0x7e600` (name at `+0x38`), init table at `0x7e884` (121 command/data/delay entries, MIPI-DCS style: `2a/2b/2c`, `36`, `3a=55`) |
| Screen reset | The SoC's dedicated reset output (SPRs `886c`/`8874`, selector 2), not a GPIO. Stock sequence at `0x02002bb0`: high 10 ms, low 10, high 50, low 200, high 50 |
| Backlight | Power-management register `0x54` bit 6 (read `54`, write `55`), stock `0x0202ada4` |
| Buttons | Seven keys on one resistor ladder, ADC channel 3, tolerance 29 (stock table at RAM `0x02078894`, flash `0x7aa94`). Measured with a running image while the owner pressed them in order (`logs/keys-165958.log`), as key: stock centre / value read / stock code: POWER 15 / 6 / 38, UP 132 / 131 / 30, SHUTTER 255 / 240 / 39, BACK 514 / 514 / 32, M 712 / 705 / 34, PRINT 791 / 788 / 33, DOWN 921 / 916 / 31. Idle reads 1023. UP, DOWN, POWER are left of the screen, BACK, M, PRINT right of it, SHUTTER on top |
| Other pins | Status LED: PA7. Lamp ("ir" device): PB0, active high. PE15 and PB1 are configured as inputs by the key driver; PE15's role is **unknown** (the screen driver also drives it low once). Leave PE15 alone |
| Power-up | Same power-management sequence as the Action Vision (the non-Silvergear branch of `apx_power_domain_enable`) |
| Image sensors | **Tried on the device on 2026-12-20 at 21:22 (`sensorid/`, launched with `tools/ramlaunch.py`; log `logs/sensorid-20261220-212220.log`, not in Git): with the stock select sequence for index 0 and then for index 1, a sensor acknowledges at I2C `42/43` and returns ID `39` both times; nothing answers at `dc` or `78`. So the fitted type is `39`, the one the SDK drives on the sister cameras. Not shown: that the two selections reach two different chips (both answer alike), and which lens is which. The data-in register already held `39` on entry, left by the stock firmware's own probe. All registers were back to their entry values afterwards except PD1, left high. ** **Live preview ran on the device on 2026-12-20 (`preview/`, build `3a60c76a6926080e`, built on the standalone SDK, the first such image to run on the camera; frames fetched with `preview/fetch_frame.py` into `logs/preview/`): both sensors take the 349-pair ID 39 table and deliver 640x480 frames (first frame 97 to 158 ms after capture on, no error events; 11.9 frames per second measured once, in dim light). The two selections are two different chips: the owner confirms index 0 is the front lens and index 1 the selfie lens (screen side). Pictures upright, colours natural once the white balance settles; the selfie one (index 1) is mirrored, as a selfie camera should be (owner). The owner sees diagonal tearing on the screen when moving; a frame kept during a pan and fetched over USB (`logs/preview/pan.png`) is blurred but has no tear, so the tear is made on the way to the screen, not in the capture. Fixed the same day (build `ef31694bd32b24b1`, log `logs/preview-te-*.log`): the picture is turned in software into the panel's own order (MADCTL 00) and each frame starts at the panel's TE event, as the stock firmware does (its table sends `35 00`); opt-in `APX_LCD_TE_SYNC` in the SDK's `display_st7789.c`, on for this board only. Owner: tearing gone, picture upright. Measured: TE period 624/32768 s (52.5 Hz), every frame started at a TE event, transfer ends 21.9 ms after it, software turn 14 ms, still 12 fps. Rate 11.9 to 13.0 frames per second on both sensors.** The rest of this cell is static analysis (`re/sensor/notes.md`, by a sub-agent; the select sequences were re-read against `re/mine.dis` before the run; `sensorid/NOTES.md` lists what the notes omit). Two sensors, one enabled at a time (selection byte RAM `0x02082e50`, 0 at boot; toggle `0x02049570`, init `0x02049048`). Shared I2C on PD13/PD15 (hardware controller, 200 kHz, divider 143), MCLK on PD10, DVP on PD2..9, 11, 12, 14. Power-downs, active high (inferred from the symmetry of the two sequences): PD1 for index 0, the `8868` bit 12 output (code 20) for index 1. Four 640x480 profiles at flash `0x7ec54`: IDs `3a`, `35`, `20`, `39`; the `39` table equals the SDK's except two bytes. Which chips are fitted and which lens is index 0 cannot be read from the dump. **The SDK's Action Vision camera path pulses PD0, which is a printer line here: never run it on this board** |
| Printer | **Static analysis (2026-12-20, `re/printer/stock_model.py`, done by a sub-agent and not re-checked), plus step 1 on the device (`printer1/`, build `0f1e4f2a5caea2a6`, 2026-12-20 about 22:00, log `logs/printer1-*.log`): head supply never raised; PA9 found high as predicted and driven low; thermistor (supply off) 814-815, the stock's coolest band; the stock busy loops last 1.333x their nominal length (its `delay_ms(1)` is 1.333 ms, the strobe unit 1.667 us), so the strobe times in the static model must be scaled by 1.333; no other printer pin changed (PA6's level register reads differently, as an input). Step 2 on the device (`printer2/`, build `aad1bcd2abb16c1c`, 2026-12-20 23:10, log `logs/printer2-*.log`), with paper in the camera (owner): PB6 raised for 1.4 ms with PA9 low and the motor phases low, stock waits `delay20(50)`+`delay20(500)` before the reads; paper sensor PA7 read 1 with the supply off and 0 on all 8 reads with it on, so the sensor is powered by PB6 and 0 = paper, as the stock code says; thermistor 814 with the supply on or off (it does not depend on PB6). Stock itself pulses PB6 high for `delay20(500)` at every power-on (0x0204aa2c), read and checked. Nothing heated or moved. Step 3 on the device (`printer3/`, build `c690e1b33dd36c8f`, 2026-12-20 23:30, log `logs/printer3-*.log`): paper feed with the stock half-step table (PD0 PE10 PA3 PE11: 1010 0010 0110 0100 0101 0001 1001 1000, routine 0x0204a75c) and timing, PB6 on, PA9 low: 24 then 160 lines, the owner saw the paper come out smoothly (so this order is forward). Measured: 13.34 ms per line (stock 10 ms nominal x 1.333, so `delay500` runs at the same 1.333x as the other loops), 160 lines in 2.13 s; paper read 0 after every line; thermistor 811-812 throughout. Nothing heated yet. Step 4, the first print, on the device (`printer4/`, build `0f0b4f62a0ba6701`, 2026-12-20 23:59, log `logs/printer4-20261220-235924.log`): the stock gray print path copied (I2C off, PB6, PD13/PD15 as GPIO, 384 bits dot 383 first, PB5 latch, PA9 pulse of (dots >> 3) + 96 units capped at 120, two half-lines of 32 passes, four half-steps per line), a 48-line test pattern then the stock 80-line feed. **It printed** (owner: no smell or smoke, text readable but mirrored left to right). Measured: 3072 pulses, 518 ms of strobe, longest 200 us, at most 12.6 ms per line; 20.0 ms per printed line, print 0.96 s, feed 1.07 s, PB6 on 2.03 s; thermistor 812-815 during the print, 807-808 just after (supply off); paper 0 throughout. So PA9 high = heat, confirmed. The mirror means buffer row k is not where the code assumed: build `689383b734e87531` reverses the pattern across the dots, and printed perfectly (owner, 2026-12-21 00:05): so text and pictures must be laid out reversed across the 384 dots compared with what `printer4/gen_pattern.py` first assumed (its header says how the rows map). **Step 5, a photo from the camera, printed (`printer5/`, 2026-12-21, logs `logs/printer5-20261221-004224.log` and `logs/printer5-swap-*.log`): live preview from either sensor (M switches), SHUTTER freezes a 640x480 frame turned into the stock print buffer (luma, stock contrast stretch 0x0204ba54 to 20..235, stock size 512 x 384 for 4:3, bilinear 4/5 scaling where stock uses its JPEG decoder), PRINT held 1 s prints it with printer4's print code. Measured on the first photo: 512 lines, 32768 pulses, 5.58 s of strobe, longest 200 us, PB6 on 12.8 s, paper 0 throughout, thermistor 806 at the start, 752 lowest during the print, 746 just after (6 counts from printer4's own 60-count stop, which the stock does not have: the stock reads the thermistor once per job and only shortens the pulses for a warmer band, refusing at band 8; build `7fc284493cb1d4e7` drops that stop and keeps the band-8 one). Build `9be6f7994dbb615e` adds the sensor switch. Owner: "it's all perfect" (picture, orientation, switch). Battery level still not measured (the stock battery read goes through a BootROM routine and PE15).** Pins as on the Silvergear, all bit-banged: PB6 head supply (high on), PA9 strobe (high heats), PB5 latch (idle high), PD13 clock and PD15 data (shared with the sensor I2C, which stock turns off around a job), motor phases PD0/PE10/PA3/PE11, paper sensor PA7 (high = none, valid only with PB6 high; PA7 is the status LED otherwise), thermistor PA6 with pull-up on ADC 1. The driver is its own, simpler than the Silvergear's, at `0x02049984`–`0x0204bfd0` (init `0x0204a9dc`): 384 dots, two half-lines of 32 passes per line, four motor half-steps per line, 672 lines per landscape photo, strobes timed by busy loops, temperature read once per job (refuses at ADC ≤ 404), paper checked every half-line, no heat history and no duty limit. It accepts a JPEG it did not take (checks: at least 512 bytes and decodable). **Stock boot leaves PA9 high, so our RAM images inherit a high strobe: an image must drive PA9 low before PB6 is ever raised.** Real timings, the thermistor curve and the supply setting are unmeasured. `printer1/` to `printer4/` drive them, each step checked in the emulator first |
| Battery | 3.7 V 1300 mAh (label) |

In short it is a hybrid of the two cameras the reference projects support: **screen side like the
Silvergear** (reset and backlight routines are instruction-for-instruction identical, the bus set-up
function too), **flash, power and USB like the Action Vision**.

### Stock firmware

- Header `BLDR`; application at flash `0x2200`, 994 sectors, loaded to RAM `0x02000000`
  (`RAM = flash offset + 0x01ffde00`). Asset table `SFAT` at `0x304`. Build strings `Ax3295B-V3.0`,
  `20260302V3.6`. Debug strings are stripped, unlike the Silvergear's.
- Device table at RAM `0x020787bc` (name, open, ioctl): battery `2002a78/20026ec`, sd-card
  `2002428/2002690`, lcd `2002640/20029c8`, usb `2002618/20025d0`, led `20024fc/2002954`, cmos-sensor
  `-/2002584`, ad-key `2002440/2002f6c`, ir `2002540/2002894`.
- Stock helpers: `gpio_configure(group, mask, input, pull)` `0x0203300c`, `gpio_write(group, mask, level)`
  `0x02033238`, `gpio_read` `0x02033260`, ADC read `0x02032c74`, PM read/write `0x0202a854`/`0x0202a8dc`,
  delay ms `0x020272d8`. GPIO groups 0..4 are banks A..E; masks are bit masks, not pin numbers.
- About 530 of its 1373 functions are identical to Silvergear functions and about 515 to Vision ones,
  so the reference projects' register documentation mostly carries over. Use `re/lookup.py` to map an
  address documented for one of them onto this firmware.

### USB behaviour

| State | Identity | Notes |
|---|---|---|
| Plugged in with no usable card | `1908:3282` "GENERAL - AUDIO" | Webcam + microphone only. No way in |
| Plugged in with a card it accepts | `0219:3280` "GENERAL - AUDIO" | Mass storage (interface 4). Accepts the vendor SCSI command `0xDA` |
| After `0xDA` | `1908:3319` "BLDR v1.00" | BootROM loader, about 1.3 s later. Screen goes black. Resets itself a few seconds after the last USB traffic |

A 64 GB exFAT card was not accepted (camera stayed in webcam mode); a 2 GB FAT32 card was.
On macOS, talking to the mass-storage or loader interface needs root, and the card's volume should be
unmounted first (`diskutil unmountDisk`).

To keep root out of the scripts, the owner starts a broker once per work session and leaves it running:
`sudo .venv/bin/python tools/camusb.py`. `camdump.py` and `lcdprobe.py` then run without sudo (an agent
can run them, and `doomlaunch.py`, **after asking the owner each time**). The broker's `seen` does not find a running
image of ours (unexplained); `apxd.py` talks to it directly. Without the broker they still work under sudo.
The broker passes any SCSI command to those two USB ids; it does not protect the flash. State on
2026-12-20: `lcdprobe.py` runs on the real camera through the broker, without sudo, with the full
loader fingerprint check (16:46). Do not ask the loader for a USB string it lacks: a first version
requested strings 1, 2 and 3 and the next command failed with an I/O error; asking only for 1 and 2
works. That string 3 was the cause is **suspected**, not isolated.

## Layout

The folder is a Git repository, public since 2026-12-20 at github.com/jonathanperret/vision-print-cam. **A push publishes:**
push without asking (owner, 2026-12-21) unless something is in doubt, such as third-party content, a licence or personal data; then ask first. The reference folders are submodules (`apxtool` too);
`Action_Digital_Kids_Camera_DOOM` is on the branch `vision-211646` of the owner's fork
(github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM), which holds our changes to it. `.gitignore` keeps out the BootROM copy, the disassemblies, the compiler sources, most
logs and everything derived from the DOOM data. Before committing, check that nothing from `dumps/` but the flash image and its README, and no personal path
is staged. DOOM-specific work of ours lives under `doom/`.

| Path | What |
|---|---|
| `dumps/stock-flash.bin` | This camera's flash, read twice with identical results (sha256 `10a80f9b…987c`). The restore image. Original copy in `~/Backups/print-camera-211646/` |
| `dumps/bootrom.bin` | Its BootROM, 64 KiB |
| `tools/camusb.py` | The USB layer, and the root broker when run by itself (see USB behaviour). Seven operations over `run/camusb.sock`: seen, select, info, claim, cmd, cmd_out, release. `Cam` adds the stock-mode checks, the `0xDA` entry into the loader with its fingerprint and BootROM checks, memory read/write and launch |
| `tools/camdump.py` | Read-only dump over USB: `.venv/bin/python tools/camdump.py`. Checks the stock descriptors, the loader fingerprint and the BootROM before loading a reader into RAM; the reader rejects every erase and program request. Writes to `~/Backups/print-camera-211646/dump-<time>/` |
| `tools/build-toolchain.sh` | Builds the `or1k-appotech-elf` toolchain natively on macOS into `appotech-sdk/toolchain/install` (the old place, `Action_Digital_Kids_Camera_DOOM/toolchain/install`, is a symlink to it, which the DOOM build uses) (needs Homebrew gmp, mpfr, libmpc, isl, texinfo, meson, ninja). Logs in `logs/` |
| `probe/` | First-light payload for the BootROM loader (`make -C probe` gives `build/lcdprobe.bin`, linked at SRAM `0x2000`). A small interpreter of register operations (read, write, update, wait, screen byte, fill) that only accepts the screen path's registers and keeps the watchdog fed; it knows nothing about the board |
| `tools/lcdprobe.py` | Host side of the probe: `.venv/bin/python tools/lcdprobe.py` (`--snapshot-only` reads registers and changes nothing). Enters the loader through `camusb.py`, uploads the payload, snapshots the registers, sets up the bus, resets the panel, sends the panel table read from the dump, draws eight colour bands and a white square at the origin, turns the backlight on, holds 30 s (`--hold N`; `--after 20` sends extra command bytes after the panel table). Log in `logs/lcdprobe-<time>.json` |
| `tools/doomlaunch.py` | Loads the DOOM build and the reference project's E1M1 WAD into RAM through the broker and starts it: `.venv/bin/python tools/doomlaunch.py` (`--dry-run` touches nothing). Works from stock mode, from a running image of ours (it sends it back to the loader) or from the loader. Refuses a manifest for another board. Nothing goes to the flash or the card |
| `tools/ramlaunch.py` | Loads any RAM image built for this board and starts it: `.venv/bin/python tools/ramlaunch.py DIR/build/NAME.manifest.json` (`--dry-run` opens no USB). It is `doomlaunch.py` without the WAD, so the same ask-the-owner rule applies |
| `tools/apxd.py` | Talks to a running image (USB `1908:3319` "JT5295 SDK Debug"), no root: `info`, `logs`, `keys [seconds]` (ladder value and decoded key at each change), `reboot` |
| `re/` | Analysis. `prepare.py` regenerates the application images, disassemblies (`mine.dis`, `vision.dis`, `silver.dis`) and the function index; `lookup.py SRC DST ADDR…` finds a function of one firmware in another; `calls.py NAME TARGET…` lists calls with their constant arguments |
| `Action_Digital_Kids_Camera_DOOM/` | Reference: DOOM for the Vision and Silvergear, with the SDK (`firmware/sdk`), toolchain patches and both stock dumps. github.com/matu6968/Action_Digital_Kids_Camera_DOOM at `c3c8668`. Local changes (`git status` there lists them): `toolchain/build.py` takes extra configure arguments from `APPOTECH_EXTRA_CONFIGURE`; a third board `vision-211646` (`firmware/sdk/boards/vision-211646/`, `firmware/boards/vision-211646/`, `firmware/port/input_vision211646.c`, the `Makefile`, `tools/manifest.py`); `sdk/src/power.c` takes `APX_POWER_KEY_ON_LADDER`; music in `firmware/port/` (`music_fm.c/.h`, `music_tables.inc`, `music_data.inc`, copied from `doom/music/`, mixed in by `i_sound_jt5295.c`); `BOARD_RAM_ONLY` in the three `doom_board.h` (1 for this board), under which `I_Reboot_console` (`port/i_system_jt5295.c`) returns and `G_DoCompleted` (`GBADoom/source/g_game.c`) restarts the map. Build: `PATH=$PWD/.venv/bin:$PATH make -C Action_Digital_Kids_Camera_DOOM/firmware BOARD=vision-211646` (needs `pyelftools` in `.venv`) |
| `doom/music/` | The game's music. `gen_tables.py` reads the shareware `shareware/doom1.wad` (kept in Git unmodified, with a notice beside it; v1.9, md5 `f0cefca49926d00903cf57551d901abe`, matches DoomWiki) and writes `music_tables.inc` (sine, gain, pitch, envelope tables) and `music_data.inc` (the GENMIDI instruments and the MUS scores of E1M1 and the intro). `music_fm.c/.h` is a simplified two-operator FM synth: 12 voices, 16 kHz mono, integers only. `host_render.c` renders a track to WAV on the Mac (`e1m1.wav`, `introa.wav`). After a change, copy the four files into the clone's `firmware/port/` |
| `doom/e1maps/` | Feasibility of the rest of episode 1 (2026-12-20, Mac only). GBADoom's converter (GbaWadUtil at commit `4ea9f48` with the `gbadoom.wad` of `202996b`, built with Homebrew Qt; the current version writes a format this engine does not read), `mkseed.py`, a fixed copy of `wad_trim.py` (keeps the baron's fireball for E1M8), `breakdown.py`. `trimmed/E1Mn.wad` with a report beside each; `trimmed/E1M1.wad` is byte-identical to the clone's `wad/doom1_e1m1.wad` |
| `re/sensor/` | Static analysis of the image sensors: `notes.md` and the scripts behind it (`sensors.py`, `fn.py`, `fdiff.py`, `sprs.py`). Summary in the hardware table |
| `re/printer/` | Static analysis of the printer: `stock_model.py` (formulas and function map), `region.txt` (the driver's disassembly), `dis.sh`. Summary in the hardware table |
| `emu-rs/` | **The emulator** (the only one since 2026-12-21), in Rust: a dependency-free core, a headless CLI, and a WebAssembly build with a web page (`./build-web.sh && ./copy-assets.sh && ./serve.py`, then http://127.0.0.1:8642/; the page reloads itself when its files change). Runs our images unmodified: `target/release/vpcemu-rs doom` (DOOM), `vpcemu-rs run DIR/build/NAME.manifest.json` (any image), `--seconds N --key T:NAME:D --shot T:out.png --wav out.wav`; `vpcemu-rs loader` with `python3 emu-rs/tools/run_lcdprobe.py --after 20` runs the first-light payload with the real `lcdprobe.py` operations. Modelled: CPU, timing (matches the SDK's two clock calibration figures), the screen through both the byte path and the compositor frame path, key ladder, PM chip, watchdog, UART, read-only flash, audio to WAV; details and sources in `emu-rs/README.md`. Bench models of the experiments (`core/src/lab.rs`, all off by default, also as the old `VPCEMU_*` variables): write trace, register presets, ADC 1, timer 3 (from the stock set-up), paper sensor (as measured in printer2), and **invented** ones: I2C devices, two ID 39 sensors, capture block, TE line, and a thermal head that also draws the paper (`--paper out.png`; the page shows the strip growing out of the camera, Tear off, Save PNG). The paper moves 4 half-steps per dot row through the stock half-step table; its orientation (dot 383 left, first line on top) is the one in which printer4's pattern reads correctly, as on the owner's print; **the heat-to-darkness curve is invented** (black at 4 ms of heating), and where the paper leaves the camera is not established (the page draws it out of the top). Checks: `tools/check-equivalence.sh` compares a scripted DOOM session with `tools/doom-session.ref`, recorded from the C emulator before its removal (identical screenshots, sound and trace); the experiments' `run_emu_checks.sh` gave the same write lists, reports, head checks and pixel-identical screenshots as their C copies on 2026-12-21; `node tools/browser-check.mjs OUTDIR` drives the page in headless Chrome (including `?prog=printer4`, a local-only printer test not in the menu). Not ported: the C emulator's SDL window (the page replaces it). The page is rebuilt and published to the `gh-pages` branch on every push to main by `.github/workflows/pages.yml` (wasm, page files and the committed Rust images are rebuilt; the DOOM image, the printer test image and `camera.png` are carried over unchanged from gh-pages; nothing is pushed if the site is identical), served at https://code.jonathanperret.net/vision-print-cam/. `publish-pages.sh` (shares `assemble-site.sh` with the workflow) is still how the DOOM image changes: it builds from the Mac's DOOM build and replaces the branch (**it publishes**: same rule as a push, run it without asking unless something is in doubt, owner 2026-12-21); the published page fetches the upstream project's E1M1 WAD and carries our DOOM image, which contains the music scores. `web/camera.png`, the photo frame, comes from a third-party mock-up and is not in Git |
| `printer5/` | Camera photo print: preview + printer4's print path (summary in the printer cell). Checks run in `emu-rs` (`./run_emu_checks.sh`) |
| `rust-sdk/preview-rs/` | The live preview ported to Rust over the C SDK (2026-12-21, by a sub-agent): `sensor.rs`/`capture.rs` copy `preview/`'s sensor and capture code write for write (in emu-rs the three sensor starts of a scripted run are identical to the C build's, checked again by hand), bank D writes limited to bits 1..15 at compile time. **Ran on the camera** (build `d2262f4b826bd162`, `logs/preview-rs-20261221-003931.log`): sensor 39 found, first frame 158 ms after capture on, 12.0 frames per second, every frame at a TE event, software turn 418 ticks (12.8 ms; C: 14 ms). Owner: "works flawlessly". The first Rust image to drive the sensors |
| `rust-sdk/pd1000/` | Pocket Dimensional 1000 (Julien Dorra's photographic hunt, github.com/juliendorra/pocket-dimensional-1000 at `ba2c30fe`; that repository has no licence file; the owner reported on 2026-12-21 that Julien Dorra is fine with the port being published, here and on the web page) as a RAM image (2026-12-21, cloud session): the game's engine ported to Rust (`core/`, checked against the original C call by call on 32 scenes, 0 differences, `check/`), printer5's sensor, capture and printer files linked unchanged, sound through the SDK speaker driver. In `emu-rs` (`run_emu_checks.sh`, printer5's checks through `tools/p5check.py`): shots, 500-line receipts, refusals and stops all as expected, every register write as the DOOM image's, head passes as the stock loop's. **Not run on the camera**; launching it is the owner's decision (`README.md` there) |
| `sdboot/` | Starting our images from the memory card (2026-12-21, cloud session; **not run on the camera, nothing written to flash**): the SDK's `sd-boot` launcher built for this board (lists `0:/APPS/*.APX`, made by `appotech-sdk/tools/pack_app.py`; `AUTOBOOT.TXT`), pd1000 packed, the SD driver's pin writes compared with this camera's stock firmware (`SD-PINS.md`; one difference, PA1's direction, fixed by `appotech-sdk-sd-pins.patch`, not yet in the fork), the chain checked in `emu-rs` with its **invented** SD card model (`--sd`, `tools/mkfat32.py`), and the plan for a power-on launcher (`README.md`: replacing the stock firmware, or a hook in front of it) |
| `rust-sdk/` | Feasibility study of Rust on this CPU, done in a cloud session on 2026-12-20 (merged from branch `rust-sdk-study`): rustc with rustc_codegen_gcc and a cross libgccjit from rust-lang's GCC fork with our GCC patch; target file poses as `sparc` for the C ABI. `REPORT.md` and `NOTES.md` say what was done; a no_std example with embedded-graphics ran in `emu-rs` there; since then the demo (`demo/`, owner: "worked great", 2026-12-21) and the preview (`preview-rs/`) have run on the camera, built here with the workflow's toolchain in `rust-sdk/toolchain`. Building the toolchain: about 1.5 h on 4 cores and 12 GB of disk (`build.sh`, not re-run end to end) |
| `emu-rs` stock mode | `vpcemu-rs stock` boots `dumps/stock-flash.bin` from the BootROM to the stock firmware's main loop (boot sound, key beeps), 2026-12-20; the screen stays green: no camera, ISP or JPEG model, and the UI is never drawn. Flash erase/program go to a copy in memory and are logged (none in a 6 s boot). Modelled and invented parts are listed in `emu-rs/core/src/stock.rs` |
| `emu/` (removed) | The first emulator, in C (`vpcemu`, SDL2 window), and its per-experiment copies `*/emu-copy/`: retired on 2026-12-21 once `emu-rs` did everything they did (see the `emu-rs` row); they are in the Git history (last in commit `0b270b0`) |
| `appotech-sdk/` | **The SDK every non-DOOM image of ours builds on** (since 2026-12-20), with its research notes (`research/*.md`). Submodule on the branch `vision-211646` of github.com/jonathanperret/appotech-sdk (a fork of matu6968/appotech-sdk at `9d2445c`): one commit adding `boards/vision-211646`, `APX_POWER_KEY_ON_LADDER` in `src/power.c`, the board name in `Makefile` and `tools/manifest.py`, `APPOTECH_EXTRA_CONFIGURE` in `toolchain/build.py`. `third_party/tinyusb` must be initialised inside it. It holds the compiler (`toolchain/install`, not in Git). Its examples for camera, printer and SD are not vetted for our pins: do not launch them. The DOOM port keeps its own older SDK copy, which has three things this one lacks (sparse ADC polling, gapless audio streaming, `APX_NO_STORAGE_COMMAND`); a check on 2026-12-20 (not kept in Git) found the sensorid image built on either copy writes the same registers in the emulator. The first image built on it to run on the camera was the live preview (2026-12-20); `preview/` and `printer1/` to `printer4/` all build on it (the sensorid run of 21:22 was built on the DOOM copy) |
| `apxtool/` | The USB host library by the same author (github.com/matu6968/apxtool at `ae9d505`, unmodified). `tools/apxd.py` imports it; `tools/camusb.py` takes the published BootROM image from `apxtool/research/` |
| `luxorparts-kdc030d-re/` | Reference: USB dump and patch tooling for another JT5295 print camera, on macOS. github.com/tbelbek/luxorparts-kdc030d-re at `c385002`, unmodified. `camdump.py` imports its `tools/flstub.py`; the USB constants in `camusb.py` come from its `device/kdc_dump.py` |
| `compilers/` | Deleted on 2026-12-20 (it held the pinned GCC and binutils checkouts, 2 GB); to rebuild the toolchain, check them out again at the pinned versions (`appotech-sdk` README) and apply the saved patches |
| `.venv/` | Python environment with `pyusb` (create with `uv venv .venv && uv pip install --python .venv/bin/python pyusb`) |

The three reference folders are third-party git clones. Read their code before running it, and do not
run their launch or install scripts on this camera as they are: they are written for Linux and for
the other two boards.

## Plan and state

1. Done: identify the chip, dump and verify the flash, find screen, reset, backlight, buttons, power
   sequence.
2. Done: screen bus timing words and pin groups confirmed from this firmware (`0x020309f8`,
   `0x02034c3c`): `a808=6`, `a80c=0x44`, `a810=0x090000ff` as on the Silvergear, divider **11**
   (15 there). The panel also uses its tearing-sync line (PE3, input).
3. Done: toolchain built (binutils, GCC 16.2.1, picolibc, libgcc; all four stages logged in
   `logs/`); `make -C probe` gives a 1,688-byte payload.
4. Done, first light: `tools/lcdprobe.py` ran on 2026-12-20 at 16:29 (sudo), 16:39 and about 16:42
   (broker), every step without an error (`logs/lcdprobe-2026122*.json`). **The owner saw the colour
   bands on the screen** (reported for the last run and for an earlier one). So the bus set-up,
   timing words, divider 11, reset sequence, panel table and backlight bit are right. Not yet
   recorded: nothing more for the geometry (see below).
   - **Orientation** (owner's photo, camera held normally, screen landscape): the panel's origin is at
     the top right; its 240 axis runs downwards, its 320 axis runs right to left. For a landscape
     picture that is the SDK ST7789 driver's rotation 3 (`MADCTL 0xa0`), **not yet tried**.
   - **Colours**: with the stock table as it is (it ends `11, 21, 29, 2c`) every pixel came out
     inverted. With `--after 20` (inversion off) the owner saw true colours: black at the left, red
     at the right, white square at the top right. This is for bytes sent one by one; the SDK's
     frame path through the compositor is **not yet tried**. Why the stock firmware needs `21` is
     unknown; its picture path has `a85c=82100008` where the SDK driver writes `02100008`, which may
     be a data inversion bit (**unverified**).
5. Done, 2026-12-20: **DOOM runs on the camera from RAM.** Board definition `vision-211646` (this camera's panel table with
   `20` for `21`, the Silvergear's screen driver at rotation 3, the Action Vision's flash and power settings, one-bit SD,
   printer and sensors not touched, no status LED because PA7 is also the UART). The owner reports: picture great, sound
   works, no music (the port has none), game plays. The image reported 144 MHz and 35 frames per second.
   With the measured key mapping (`firmware/port/input_vision211646.c`: UP forward, DOWN back, BACK and M turn,
   SHUTTER fire, PRINT use, POWER tap next weapon, held 0.65 s menu, held 3 s power off) the owner reports the keys work.
   - **Music**: added the same day (see `doom/music/`). The owner reports it "plays great in the map". Still 35 frames per
     second and no audio underruns reported by the image. Only E1M1 and the intro have a score.
   - **End of level**: the reference port reboots into the flash when E1M1 is finished, which on this camera, with
     nothing of ours on the flash, was a reboot to the stock firmware (owner's report). The build now restarts the map
     instead. Launched and running at 20:33 (`logs/doomlaunch-203342-restart.log`); **the owner has not yet reached the exit with it**.
6. Episode 1 beyond E1M1: not done. The data buffer is 1.5 MiB (limit 1,572,848 bytes with the footer) and holds one
   trimmed map. Sizes from `doom/e1maps/`: E1M1 1,513,900, E1M8 1,529,636 and E1M9 1,472,868 fit; E1M2 1,852,320,
   E1M3 1,904,608, E1M4 1,879,644, E1M5 1,776,672, E1M6 1,885,180, E1M7 1,772,596 do not (200 to 332 KB over, mostly
   sprites and wall patches; each file also carries about 250 KB of sounds and a 68 KB title picture). None of the new
   files has been run. Still needed: cuts or more RAM for data, a map swap at the exit (from the card, a path untested
   here), and a rework of the port's single-map patches.
7. Not done: anything on the flash (cold boot), the SD card path (the WAD came over USB), power-off from the game
   (POWER held 3 s is coded, untested), the image sensors, the printer. In the stock webcam mode the Mac can already
   take frames from the camera. Seen once and not explained: after an image was sent back to the loader, the loader stayed on the bus for
   more than 4 s instead of resetting to the stock firmware.

Open questions: what PE15 is (not the sensors, not the printer); whether the stock firmware can print a JPEG that
it did not take itself; the printer's pins and timings.
