# Vision Print Camera 211646: firmware work

A kids' camera with a built-in thermal printer, sold by Action as "Vision instant camera en printer"
(article 3222538; label: "Print Camera, Model No. 211646", Vision Products, Apeldoorn). We run our own
code on it, loaded into RAM over USB.

**How to keep this file.** It is read at the start of every session: only rules, facts needed for most work, and where things are.
Everything here was read from the device or its firmware dump unless marked **unverified**; when you add a fact, say how it was
established. Measurements, build numbers and stories go in the notes of the folder concerned (or [HISTORY.md](HISTORY.md), which holds
the long version of this file as of 2026-12-23), with a line here only if others need it.

## Rules

- **Nothing is written to the camera's flash without the owner's explicit go-ahead**, each time. Written so
  far, each time on the owner's yes: our camera application, on two cameras (2026-12-24 and 25; "Installed in the flash" below). A RAM launch disappears at power-off; a flash write does not.
  The stock firmware itself does write its settings sector, `0x1f8000`.
- **Never put a file named `DestBin.bin` in a card's root folder**: the stock firmware would erase the whole flash at power-on and
  program the file in its place, with no check (`re/stock-updater.md`).
- **Launching on the camera** (`ramlaunch.py`) and unmounting its card first: no need to ask while the owner's broker (`tools/camusb.py`) is
  running (owner, 2026-12-23). If it is not running, ask. This covers RAM launches only, never a flash write.
- **One session at a time has the camera** (several work here at once). Before any USB contact with it, the disk of its card included, run `python3 tools/camclaim.py`: if another
  session has it, write to that session and wait; never launch over it. `ramlaunch.py` takes the claim itself (`--who "SESSION" --what "WHAT FOR"`) and refuses otherwise. Renew it while the
  owner is still testing (`camclaim.py take`), and give it back as soon as you are done (`camclaim.py done "SESSION"`). What the owner says goes first.
  If another has it, stand in the queue (`camclaim.py wait "SESSION" "WHAT FOR" [MINUTES]`), and when you give it back write to the next one.
  Be ready when your turn comes (owner, 2026-12-24): programs built and passed in the emulator, commands in a script, the owner's steps written. Camera time is for the camera:
  give it back if something has to be changed or rebuilt meanwhile.
- **Whatever needs the owner goes on their page** (http://127.0.0.1:8212, owner's request, 2026-12-24): `camclaim.py ask "SESSION" "STEP" ["STEP" ...]`, short steps in
  plain words, as well as in your own chat; `ask "SESSION" ""` as soon as it is done. Do not leave a request there that no longer holds.
- **Take pins and timings from this camera's own firmware**, not from the other boards. Do not launch
  the Vision or Silvergear builds on it "to see": this board has a print head and a motor, and a wrong
  pin assignment could energise them. The same goes for the examples of the C SDK (`appotech-sdk`, no longer here), and for the launch and install
  scripts of the reference folders.
- **Never run the C SDK's Action Vision camera path (`camera.c`) here**: it pulses PD0, a motor phase on this board.
- **The hardware reference (`docs/hardware/`) and the emulator are updated together** (owner, 2026-12-26): a hardware fact learned or corrected goes into both in the same piece of work,
  the emulator with a test of it; if it cannot be modelled, `emu/README.md` says so. **The reference is not a journal**: it holds only the latest state of the knowledge, so replace what was wrong or
  open instead of adding to it, with no dates, attempts or "before". How a fact was found goes in `re/`.
- **The stock firmware is the reference** for how a peripheral is driven; the C SDK our drivers were first written from was reverse engineered, and partly made up (owner, 2026-12-24).
- **Printer**: drive PA9 (strobe) low before PB6 (head supply) is ever raised; the stock firmware leaves PA9 high and RAM images
  inherit it. Do not enable interrupts while PB6 is on. `apx`'s printer module already does this.
- **Leave PE15 alone**: its role is unknown.
- **Do not interrupt a USB session with the loader half-way**, and do not unplug during one. A power
  cycle (unplug, off, on) usually brings the stock firmware back. When it does not (black screen, seen once, 2026-12-23), press the
  **reset button in its small hole** with a paperclip: that did it (`CAMERA-TESTS.md`, "Black screen").
- Unmount the camera's card (`diskutil unmountDisk`) before any USB session. Its contents are throwaway (owner, 2026-12-23): no need to ask or warn about them.
- **A push publishes** (public repository, and the web page is rebuilt from main). Push without asking (owner, 2026-12-21) unless
  something is in doubt, such as third-party content, a licence or personal data; then ask first. Before committing, check that
  nothing from `dumps/` is staged but the flash image, the BootROM and the README.
- `dumps/stock-flash.bin` is public on the owner's decision; its 38 JPEGs are firmware artwork. A dump taken after photos were
  stored on the flash may hold them: look before committing a new one.
- Do not delete the owner's forks `gcc`, `binutils-gdb`, `picolibc`, `rustc_codegen_gcc` or their `vpc-*` tags: the published Rust
  toolchain release points to them for its sources (GPL).

## Installed in the flash

- Two 211646 (both with flash chip `5e4015`) start `rust-sdk/camera-app` by themselves: seen by the owner after a power off and on. The first, given
  away, has build `23bc932089652388`; the one at hand has `4441dd8260715fb6` since 2026-12-25 (evening; 86 sectors, 6.7 s, read back). The settings sector and the album are the stock ones, the stock photo frames are gone.
- The installer is started from the application's own list (`APPS/installer.elf`, USB cable in), as done on 2026-12-25. It, the restorer (**emulator only**), the starter and the notes: `rust-sdk/flashwrite`, `rust-sdk/flashboot`, `re/flash-replacement.md`.
  An image or installer for a camera that has our starter is made with `--starter rust-sdk/flashboot/installed/flashboot.elf`, the installed one. The
  four-byte switch over stock code took without an erase, as did 16 test pages.
- With our application in the flash the camera is no longer in stock mode after a restart. On BACK held at power-on the starter goes to the USB loader
  in the emulator; on the camera that very likely fails (`re/cold-start.md`: the loader's stack; the starter in the cameras does not have the correction).
  From the application itself `ramlaunch.py` works since build `532abc7204576650` (loader there in 1.09 s, 2026-12-25).
  M held gives the stock firmware (camera, 2026-12-25), **if POWER is let go early**: with both held until the menu shows, it is ours that starts.
- The BootROM does not start from the card while the flash is valid (tried on the camera, by a restart and by a power-on, 2026-12-24).

## Hardware

| | |
|---|---|
| SoC | AppoTech/Buildwin JT5295 (AX3295B family), OpenRISC, little endian, no branch delay slots, 144 MHz in our images. BootROM: `dumps/bootrom.bin`, identical to the published one |
| Flash | 2 MiB SPI NOR, JEDEC `5e4015` (Zbit ZB25VQ16). **Another 211646 has `856015`** (Puya P25Q16H; reported by Julien Dorra, github.com/juliendorra/pocket-dimensional-1000). Same size and commands. The stock firmware reads the ID at boot but never checks it (`re/flash-id.md`); nor does our driver since 2026-12-23 (older images refuse unknown chips) |
| Screen | NV3030B, 240 x 320 native, 8-bit bus, RGB565. Held normally (landscape), the panel's origin is at the top right, its 240 axis runs down, its 320 axis right to left. Panel table at flash `0x7e600`, sent with `20` in place of its `21` (else colours are inverted when the CPU sends the pixels). Tearing line PE3, period 624/32768 s; for a tear-free picture send frames in panel order (`MADCTL 00`) from that event (`APX_LCD_TE_SYNC`) |
| Screen reset, backlight | Reset: the SoC's own output (SPRs `886c`/`8874`, selector 2). Backlight: power chip register `0x54` bit 6 |
| Keys | Seven on one resistor ladder, ADC channel 3, tolerance 29. Value read / SDK flag: POWER 6 / POWER, UP 131 / UP, SHUTTER 240 (254 another day) / SHUTTER, BACK 514 / EXIT, M 705 / MODE, PRINT 788 / PRINT, DOWN 916 / DOWN; idle 1023. UP, DOWN, POWER are left of the screen, BACK, M, PRINT right, SHUTTER on top. Each has its own resistor; DOWN, BACK, M and PRINT can be read two at a time, POWER hides all others (`re/keys/README.md`) |
| Other pins | PA7: the blue of the status LED (1 = lit; seen 2026-12-23) and the paper sensor. The UART can use it too (route 6, which the BootROM selects); our programs put the UART's TX on no pin (`jt5295/src/console.rs`), so their UART log is for the emulator only. They then leave PA7 as inherited: an output low after the stock firmware (camera logs of 2026-12-20). After a print it keeps the sensor's last reading, so it stays lit after "no paper" (level read on the camera). Its red is off without USB and usually on with it, but has been seen off with USB plugged in (owner, 2026-12-25), so it is not simply wired to the USB supply. The stock LED code drives PA7 only: probably the charging circuit's own, off when full (inferred; the power chip driving it is not ruled out). PB0: lamp, active high. PB1: input set by the key driver |
| Power-up | A program started from the flash must switch on the power chip's supplies and selector 0 (`8868` low six bits `30`), then wait 525 ms before the sensors (Julien Dorra, on a 211646); one started in RAM inherits it from the stock firmware. Since 2026-12-24 every program's start does all of it when it is not done (`rust-sdk/jt5295/src/cold.rs`; compared with the stock boot, emulator only: `re/cold-start.md`, suite `cold`). The printer's pins too: `printhead::cold_setup` (`rust-sdk/apx`), called by every printing program after `strobe_low`, sets them as the stock boot does (`0x0204a9dc`) if it has not run |
| Image sensors | Two, one at a time, both ID `39` at I2C `42/43`: index 0 is the front lens, index 1 the selfie lens (screen side; its picture is mirrored). I2C on PD13/PD15, **shared with the print head**; MCLK PD10; data and sync PD2..9, 11, 12, 14. Power-down, active high: PD1 (index 0), `8868` bit 12 (index 1). 640x480, about 12 frames per second. Working code: `rust-sdk/apx/src/sensor.rs`, `capture.rs`, `camera.rs`; analysis: `re/sensor/notes.md` |
| Printer | 384 dots, all bit-banged: PB6 head supply (high on), PA9 strobe (high heats), PB5 latch (idle high), PD13 clock, PD15 data, motor PD0/PE10/PA3/PE11, paper sensor PA7 (0 = paper, 1 = none, both seen on the camera; valid only with PB6 on), thermistor PA6 on ADC 1 (stock refuses at 404 or less). Rows are laid out reversed across the 384 dots. The stock busy loops last 1.333 times their nominal time. Stock takes no pause between jobs. Working code: `rust-sdk/apx/src/printhead.rs`; notes: `re/printer/photo-print.md`, and of the earlier steps `re/printer/printer1.md` to `printer4.md` |
| Interrupts, CPU | Measured on the camera: `re/interrupts.md`, `re/cpu.md`. **Unaligned loads and stores are silently skipped.** After writing code, SPR `0x2008` = 0 while the instruction cache is off; off and on alone keeps the old code. Two caches of 8 KB; a miss costs about 41 cycles; multiply and divide 16. The stock firmware leaves the instruction cache on; our start-up code empties it (`re/cpu.md`) |
| Battery | 3.7 V 1300 mAh (label). Level never measured by our code |

The screen side is like the Silvergear's; flash, power and USB are like the Action Vision's.

### Stock firmware

- Header `BLDR`; application at flash `0x2200`, 994 sectors, loaded to RAM `0x02000000`
  (`RAM = flash offset + 0x01ffde00`). Asset table `SFAT` at `0x304`. Build strings `Ax3295B-V3.0`, `20260302V3.6`. Text log: UART at 115200 on PA7, from power-on; in the
  emulator a normal boot prints only `PSRM:`, `4MB`, `pass` and `RC128k`. The application's other messages are JPEG register dumps and memory pool errors.
- Device table at RAM `0x020787bc` (name, open, ioctl): battery `2002a78/20026ec`, sd-card
  `2002428/2002690`, lcd `2002640/20029c8`, usb `2002618/20025d0`, led `20024fc/2002954`, cmos-sensor
  `-/2002584`, ad-key `2002440/2002f6c`, ir `2002540/2002894`.
- Helpers: `gpio_configure(group, mask, input, pull)` `0x0203300c`, `gpio_write(group, mask, level)`
  `0x02033238`, `gpio_read` `0x02033260`, ADC read `0x02032c74`, PM read/write `0x0202a854`/`0x0202a8dc`,
  delay ms `0x020272d8`. GPIO groups 0..4 are banks A..E; masks are bit masks, not pin numbers.

## Talking to the camera

| State | USB identity | Notes |
|---|---|---|
| No usable card | `1908:3282` "GENERAL - AUDIO" | Webcam and microphone only: no way in from a normal computer |
| With a card it accepts | `0219:3280` "GENERAL - AUDIO" | Mass storage; accepts the vendor SCSI command `0xDA`. A 2 GB FAT32 card works, a 64 GB exFAT one did not |
| After `0xDA` | `1908:3319` "BLDR v1.00" | BootROM loader, screen black. Resets itself a few seconds after the last USB traffic |
| Our image running | `1908:3319` "JT5295 SDK Debug" | `tools/apxd.py`, no root |

1. The owner starts the root broker once per work session: `sudo .venv/bin/python tools/camusb.py`. The other tools then run
   without sudo. It passes any SCSI command to those USB ids; it does not protect the flash.
2. Unmount the card, then `.venv/bin/python tools/ramlaunch.py DIR/build/NAME.elf` (`--dry-run` opens no USB).
   It uploads what is in the file and starts it, nothing else.
   It works from stock mode, from a running image of ours, or from the loader.
3. `tools/apxd.py`: `info`, `logs`, `follow`, `keys [seconds]`, `read ADDR LENGTH [FILE]` (memory, hex), `call ADDR|FILE [VALUE...]` (runs a routine in the middle of any program built since
   2026-12-25, one sent along included, and prints its r11; a program that hangs does not answer), `reboot`.
   `tools/camtest.py --who SESSION stay`: restarts the camera into the application's menu, not into `APPS/autostart.elf`.

Do not ask the loader for a USB string it lacks (string 3 passes its check but has no entry in its table: `docs/hardware/soc/bootrom.md`). The broker's `seen` does not
find a running image of ours (unexplained). USB trouble seen so far: end of [CAMERA-TESTS.md](CAMERA-TESTS.md).

## Building and checking

- Every image is run in the emulator first: each experiment folder has a `run_emu_checks.sh`. The library and its printer
  driver are tested in detail, in `rust-sdk/devices`; a sample program gets a short run to see that it works, no more (owner, 2026-12-23).
- No check of which registers an image writes, nor of its disassembly: removed on the owner's word (2026-12-24; in Git up to `6e8cef6`).
- **Run the checks on GitHub, not on the owner's Mac, which overheats** (owner, 2026-12-23): push a branch named `check/...`; it runs every
  suite, in two to three minutes (nothing for a change of notes only; by hand, `gh workflow run checks.yml`). Locally, only the one suite you need.
- **Do not let the checks hold work up** (owner, 2026-12-23): push once per finished piece of work (each push cancels the branch's run before
  it), and merge to main without waiting when the images have not changed or the new code has been seen working on the camera; the suites
  then run on the `check/...` branch after the merge and you fix what they find. Otherwise merge when green.
- **Everything on the camera is Rust, with no C and no Makefile** (owner, 2026-12-24), but the game of `doom/image/`, which is C on a Rust library (`rust-sdk/doom-platform`). `cargo vpc` builds, checks and launches: [tools/vpc/README.md](tools/vpc/README.md).
  A new program: copy `rust-sdk/example`. Drivers are polled by `apx::service()`; the one interrupt is timer 2's, which starts a picture at its moment (`jt5295/src/lcd.rs`, `starter`; never while a print runs, which waits for the screen first); what a driver must have called regularly it registers
  itself (`jt5295/src/service.rs`).
- Programs are **stripped ELF files, `build/NAME.elf`** (since 2026-12-24; before, `.APX`), made from the linker's output by
  `tools/vpc/src/program.rs`, which describes the format (`tools/program_file.py` still does it for the video clip). It is the only form programs are launched and kept in Git in. The linker's own output,
  with symbols, is `build/...-linked.elf`, a build product left out of Git (`.gitignore`). Source paths in our files are fine (owner, 2026-12-24); GitHub's checks build `devices` from
  source to have it. Our names are in small letters (owner, 2026-12-24), but any case must work wherever a name is read. List:
  `rust-sdk/launcher/README.md`. `doom/image/doom.wad` is the shareware game data (`doom.elf` reads it from `APPS` on the card); the owner agreed to keep shareware data in this repository (2026-12-23).
- Submodule: `apxtool` (unmodified, for the Python host tools). The C SDK was one until 2026-12-24; nothing uses it any more. Its notes are in `re/soc/`.
- Compiler: `rust-sdk/toolchain`, not in Git: `cargo vpc setup` downloads it from this project's releases; `tools/build-toolchain.sh` builds it from its sources (on GitHub).
- `.venv/`: `uv venv .venv && uv pip install --python .venv/bin/python pyusb pyelftools`.
- The web page (https://code.jonathanperret.net/vision-print-cam/) is rebuilt and published from main by `.github/workflows/pages.yml`, from
  committed files only. It runs the committed `.elf` files (`doom/image/doom.elf` and `doom.wad`: rebuilt by `make -C doom/image`); `emu/web/camera.png` is a picture of
  Julien Dorra's mock-up, third-party.

## Where things are

"Ran" means on the real camera; otherwise emulator only.

| Path | What |
|---|---|
| `CAMERA-TESTS.md` | Tests still to run on the camera, and their precautions |
| `HISTORY.md` | How each result was obtained, in detail, up to 2026-12-23 |
| **Host tools** `tools/` | `program_file.py` makes and shows program files, and puts in their picture for the launcher (`thumbnail.png` in the program's folder); `camusb.py` USB layer and broker; `ramlaunch.py` RAM launcher; `apxd.py` talks to a running image; `camtest.py` runs a test on it from the computer (keys, log, pictures of the screen; any program of ours; ran on the camera); `campage.py` the owner's page (the session that has the camera can show its test in detail there: HTML in `run/camera-detail.html`); `gaugetest.py` presses keys over USB, by changing the key table in the program's RAM, and measures the POWER gauge, nobody at the camera; `camput.py` puts files on the card of a camera that stays plugged in, while a program that offers it runs (`camera-app`); `camdump.py` read-only dump (its reader, third-party, in `flash-reader/`) |
| `emu/` | The emulator, native and in a web page. `vpcemu FILE.elf` for our programs; with no program it boots the flash, the stock firmware by default. No special cases for one program (owner, 2026-12-23). Its README lists the options, and what is measured, inferred or **invented** |
| `rust-sdk/jt5295/` | The drivers and the start-up code, one file for each peripheral; `examples/` tries each alone, in the emulator only so far. Ran on the camera in `demo`, `camera-app` and DOOM (2026-12-24) |
| `rust-sdk/fat/` | FAT12/16/32 and exFAT: read, write, format. Tested on the Mac against a model, damaged volumes, power cuts and macOS's own tools. Ran on the camera with FAT32 (films, DOOM's data; 2026-12-24) |
| `tools/vpc/`, `tools/usb/` | `cargo vpc`; the USB tools in Rust (`launch`, `broker`, `apxd`, `camdump`, `claim`), which **have not talked to a camera yet**: until they have, the Python ones are the ones to use |
| `dumps/` | `stock-flash.bin` (the restore image, sha256 `10a80f9b…987c`; original in `~/Backups/print-camera-211646/`) and `bootrom.bin` |
| (removed) | The C SDK (`appotech-sdk`), `apx-sys` and the Makefiles: replaced by Rust on 2026-12-24; the last commit with them has the tag `c-sdk-last`. Our C programs, in Git only: `c-programs/irqtests/` and `cputests/` (interrupt and CPU tests) up to commit `66027d4`; `preview/` and `photo-print/` (`printer5` until 2026-12-23; sensors and printer) up to `c1ff899`; `printer1` to `printer4` and `sensorid` up to `686abc0`. Notes and results in `re/` |
| **Rust** `rust-sdk/` | `REPORT.md`, `NOTES.md`: how Rust works on this CPU |
| `rust-sdk/apx/` | Our Rust library, on `jt5295` and `fat`: screen, keys (several at once: `multikeys`), sensors, printer, card, flash (read only), USB disk and webcam, JPEG both ways (`jpeg`), the microphone (`mic`) (the webcam uses both and ran on the camera) and AVI video (`avi`: recorder and player, ran in `camera-app`); tested by `media` in `devices`. Sensors: feature `camera` (`sensor` for a program with its own buffers). Printer: `printhead.rs`, feature `printer`. `apx.ld`: the one linker script of all the programs but the launcher (memory map at its top); `tools/`: checks of what is printed |
| `rust-sdk/launcher/` | Lists the card's `APPS` folder and starts programs; `re/video/MOV00001.AVI` starts it from the card alone. Ran both from the clip and over USB (owner, 2026-12-24), card reading in Rust included (`kernel/`). The kernel stays in RAM from `0x023f9000` while a program runs: POWER held 2 s (`apx::Board::quit_asked`, with a gauge on the screen; then `apx::exit()`) goes back to the list if `APPS/launcher.elf` is on the card, of the same build, and else turns the camera off. Ran (owner, 2026-12-24) `camera-app` carries the kernel too (Applications): its programs come back to `APPS/camera.elf`, or restart the camera without one; started from the flash, they come back to the application there, unpacked again with a message on the screen and no restart (a loader of 8 KB at `0x023e9000`; ran on the camera, 0.7 s, 2026-12-25) (round trip ran on the camera with the C build, 2026-12-24; on the Rust drivers, and the restarts, emulator only); a change to `kernel/` changes `launcher.elf`, the clip and `camera.elf` |
| `rust-sdk/demo/`, `preview-rs/`, `keymeasure/` | Demo; live preview; key ladder measurements. Ran (the demo and keymeasure builds in Git are newer) |
| `rust-sdk/bracket/` | HDR photos: takes bursts at several exposures and HDR photos (`Camera::take_hdr`, `apx/src/hdr.rs`, feature `hdr`); its README has what the exposure registers do, measured. Ran before the Rust drivers; HDR photos ran since in `camera-app` (2026-12-25) |
| Keys: calibration, detection | The camera application's settings, "Calibrate keys" (`camera-app/src/calibrate.rs` on `apx::calibrator`), write `/KEYS.CFG` on the card, which the driving games and DOOM read (`apx::multikeys::calibration`). The program it comes from, `keycal`, ran on the camera and was removed on 2026-12-26 (in Git up to `74b2dfa`). **Which keys are down is decided in one place, `apx::decoder`; no program has its own** (owner, 2026-12-25) |
| `rust-sdk/compositor/`, `re/compositor.md` | What the compositor, the rotation engine and the overlays can do. Ran, and its pages seen (2026-12-26): **the compositor turns a landscape picture into the panel's order while it sends it, in the usual time** (order 4; registers in `docs/hardware/soc/display.md`); the rotation engine does it in 1.34 ms into another buffer; a whole-screen overlay of 8 bits with a palette works, landscape and turned; the scaler has not been made to scale |
| `rust-sdk/romprobe/`, `re/bootrom-hidden.md` | What the BootROM's hidden first KiB does, worked out on the camera without reading it: the program jumps into it with known registers, a timer stops it one instruction later each time, and the computer (`tools/romprobe.py`, `re/bootrom-hidden/`) compares. Ran (2026-12-25): what each of the 256 words does worked out, listing in `re/bootrom-hidden/listing.txt`. It holds the start-up: **the BootROM tries the flash (twice), the flash on other pins, the SD card, then the USB loader**, seen step by step. `hand.py` there also reads and writes the chip's registers on the camera from the computer. **Entering `0x100054`, `0x100070` or `0x100074` stops or freezes the camera unless SPR `0x40` points at code of ours** (the first and last are `l.rfe`); so do the ROM's own writes to `0x8848` and `0x8850` |
| `rust-sdk/devices/` | Example using sensors, printer, card and flash together. Ran |
| `rust-sdk/camera-app/` | The camera's own application, the stock firmware's functions in Rust: photo, video, play back, applications, settings, USB disk, webcam. Meant to take the flash's place. Ran (2026-12-24: photo, print, film, play back; not since the move to the Rust drivers); its README says what did and what is left |
| `rust-sdk/pd1000/` | Pocket Dimensional 1000, port of Julien Dorra's own version for this camera (their commit `409d040`), with nothing of ours added to the game (owner, 2026-12-25). Ran, its 736-line receipt included (2026-12-25) |
| `rust-sdk/drive/` | Sunday Drive, a 3D driving game, in French. Ran (the build in Git is newer) |
| `rust-sdk/windup/` | Windup Post, a game of parcels in a toy town seen from above, with pictures taken by the player and a printed sheet, in French or English. Ran |
| `rust-sdk/pagaille/` | La Grande Pagaille, races in odd vehicles on eight circuits, in French, in the spirit of Big Red Racing (1995). Ran by itself for two minutes, not played yet |
| `rust-sdk/doom-platform/` | What a program in C needs, as a static library on `apx`; `platform.h` is the interface |
| **DOOM** `doom/image/` | An example program: the image, the data of the nine shareware levels for the card, and a Makefile that rebuilds it from the owner's fork `Action_Digital_Kids_Camera_DOOM` (branch `original-wad`, before it `platform-keys`, `episode1`, `pure-rust` and `vision-211646`; not a submodule since 2026-12-24; **do not delete it**, it is the published image's GPL source). Ran, all nine levels (2026-12-24) |
| **Analysis** `re/` | `prepare.py` regenerates the disassembly of this camera's firmware (`stock-211646.dis`); `calls.py`, `sensor/fn.py`, `sensor/sprs.py` search it. The comparison with the other two cameras' firmware was removed on 2026-12-23 (in Git up to commit `305e923`) |
| `re/interrupts.md`, `re/keys/`, `re/sensor/`, `re/printer/` | Interrupts and CPU; key ladder; sensors; printer driver |
| `docs/web/` | Makes the web pages of the hardware reference (`build.py`), published with the emulator's page under `hardware/`; a dead link in `docs/hardware` stops it |
| `docs/hardware/` | **The hardware reference**: chip, registers, camera, pins, open questions, each fact with how it is known. A new hardware fact goes there and into the emulator, its story in `re/` (rule above); `check_registers.py` finds registers missing from it |
| `re/soc/` | What the C SDK's author found on the SoC, on two other cameras |
| `re/flash-id.md` | The stock firmware does not check the flash chip's ID |
| `re/usb-entry.md`, `re/video-parser.md`, `re/video-codelaunch.md` | Ways into the stock firmware: USB commands; an AVI file that overruns the video player and runs our OpenRISC code in RAM. **Ran on the camera (2026-12-23): the `--marker` build froze the device without rebooting = our own code running from a card file, no flash write, no loader; the three RAM constants transfer from emu.** `mkcodelaunch.py --lamp` then **lit the lamp on the camera** (our code calls the stock GPIO routines and drives PB0, staying frozen). Then `mkcodelaunch.py OUT.avi PROGRAM` **launched a full image of ours — the Rust `demo` — on the camera, flawlessly** (menu drew, keys worked), which **solves the screen** (our images drive the real LCD); the one hardware need was a timer-control write-poll loop (`clock.c` `apx_clock_prepare_spi`, a single `0x9800` write is dropped). The bare compositor band-draw alone does not transfer. `--on-play` defers the trigger from page-open to **playing** the clip (even frame >= 2 lands in buffer A, return slot `0x023fff14`); ran on the camera 2026-12-23 (menu fine on open, froze on play). Only the launcher fits in a clip: our other programs start at `0x02000000` (`rust-sdk/apx/apx.ld`; owner, 2026-12-24), below what the clip fills. One script does both small builds and launches of programs; `mklaunch.py` was merged into it. Committed card-ready sample: `re/video/MOV00001.AVI` (on-play, starts `rust-sdk/launcher`) |
| `apxtool/` | Third-party: the USB host library |

## Not done

- **The Rust drivers (2026-12-24) on the camera**: the "Ran" of the table is of the programs as built on the C SDK. List in `CAMERA-TESTS.md`.
- Putting the stock firmware back on a real camera.
- Whether the stock firmware can print a JPEG it did not take; what PE15 is (not the sensors, not the printer).
- Seen once, unexplained: after an image was sent back to the loader, the loader stayed for more than 4 s instead of resetting.
