# Vision Print Camera 211646: firmware work

A kids' camera with a built-in thermal printer, sold by Action as "Vision instant camera en printer"
(article 3222538; label: "Print Camera, Model No. 211646", Vision Products, Apeldoorn). We run our own
code on it, loaded into RAM over USB.

**How to keep this file.** It is read at the start of every session: only rules, facts needed for most work, and where things are.
Everything here was read from the device or its firmware dump unless marked **unverified**; when you add a fact, say how it was
established. This file and the READMEs say how things are now: no dates, build numbers (but those of what is installed in a flash) or stories, and no mention of the former C SDK (owner). Those, and measurements of one
day, go in [docs/history](docs/history/README.md), in the file named after the folder (analysis of the hardware and the stock firmware: in `re/`), with a line here only if others need it.

## Rules

- **Nothing is written to the camera's flash without the owner's explicit go-ahead**, each time. What is there now: "Installed in the flash" below.
  A RAM launch disappears at power-off; a flash write does not.
  The stock firmware itself does write its settings sector, `0x1f8000`.
- **Never put a file named `DestBin.bin` in a card's root folder**: the stock firmware would erase the whole flash at power-on and
  program the file in its place, with no check (`re/stock-updater.md`).
- **Launching on the camera** (`cargo vpc launch`) and unmounting its card first: no need to ask while the owner's broker (`cargo vpc broker`) is
  running (owner). If it is not running, ask. This covers RAM launches only, never a flash write.
- **One session at a time has the camera.** Before any USB contact with it, its card's disk included, take your turn with `tools/camqueue/camqueue.py`, and give it back after;
  no other tool checks. What needs the owner goes on its page too. How: [tools/camqueue/README.md](tools/camqueue/README.md).
- **Take pins and timings from this camera's own firmware**, not from the other boards. Do not launch
  the Vision or Silvergear builds on it "to see": this board has a print head and a motor, and a wrong
  pin assignment could energise them. The same goes for any example, launch or install script written for
  those cameras. **The Action Vision's camera path above all**: it pulses PD0, a motor phase on this board.
- **The hardware reference (`docs/hardware/`) and the emulator are updated together** (owner): a hardware fact learned or corrected goes into both in the same piece of work,
  the emulator with a test of it; if it cannot be modelled, `emu/README.md` says so. **The reference is not a journal**: it holds only the latest state of the knowledge, so replace what was wrong or
  open instead of adding to it, with no dates, attempts or "before". How a fact was found goes in `re/`.
- **The stock firmware is the reference** for how a peripheral is driven, before the notes in `re/soc/`, which are partly guesses (owner).
- **Printer**: drive PA9 (strobe) low before PB6 (head supply) is ever raised; the stock firmware leaves PA9 high and RAM images
  inherit it. Do not enable interrupts while PB6 is on. `apx`'s printer module already does this.
- **Leave PE15 alone**: its role is unknown.
- **Do not interrupt a USB session with the loader half-way**, and do not unplug during one. A power
  cycle (unplug, off, on) usually brings the stock firmware back. When it does not (black screen, seen once), press the
  **reset button in its small hole** with a paperclip: that did it (`CAMERA-TESTS.md`, "Black screen").
- Unmount the camera's card (`diskutil unmountDisk`) before any USB session. Its contents are throwaway (owner): no need to ask or warn about them.
- **A push publishes** (public repository, and the web page is rebuilt from main). Push without asking (owner) unless
  something is in doubt, such as third-party content, a licence or personal data; then ask first. Before committing, check that
  nothing from `dumps/` is staged but the flash image, the BootROM and the README.
- `dumps/stock-flash.bin` is public on the owner's decision; its 38 JPEGs are firmware artwork. A dump taken after photos were
  stored on the flash may hold them: look before committing a new one.
- Do not delete the owner's forks `gcc`, `binutils-gdb`, `picolibc`, `rustc_codegen_gcc` or their `vpc-*` tags: the published Rust
  toolchain release points to them for its sources (GPL).

## Installed in the flash

- Two 211646 (both with flash chip `5e4015`) start `rust-sdk/camera-app` by themselves at power-on. The first, given
  away, has build `23bc932089652388`; the one at hand has `4441dd8260715fb6`. The settings sector and the album are the stock ones, the stock photo frames are gone.
- The installer is started from the application's own list (`APPS/installer.elf`, USB cable in). It, the restorer (**emulator only**), the starter and the notes: `rust-sdk/flashwrite`, `rust-sdk/flashboot`, `re/flash-replacement.md`.
  An image or installer for a camera that has our starter is made with `--starter rust-sdk/flashboot/installed/flashboot.elf`, the installed one. The
  four-byte switch over stock code took without an erase, as did 16 test pages.
- With our application in the flash the camera is no longer in stock mode after a restart. On BACK held at power-on the starter goes to the USB loader
  in the emulator; on the camera that very likely fails (`re/cold-start.md`: the loader's stack; the starter in the cameras does not have the correction).
  From the application itself `cargo vpc launch` works; not from the build of the camera given away, which does not reach the loader.
  M held gives the stock firmware (camera), **if POWER is let go early**: with both held until the menu shows, it is ours that starts.
- The BootROM does not start from the card while the flash is valid (tried on the camera, by a restart and by a power-on).

## Hardware

Everything known about the chip and the board is in the hardware reference, [docs/hardware](docs/hardware/README.md), each fact with how it is known:
`camera/board.md` (the pins, and what not to touch) and `soc/overview.md` are the ways in. **No hardware fact is kept here**; only what says which page to open:

- AppoTech/Buildwin JT5295 (AX3295B family): OpenRISC, little endian, no branch delay slots. **Unaligned loads and stores are silently skipped** (`soc/cpu.md`).
- 2 MiB SPI flash, of two makes among the 211646 (`camera/flash.md`); NV3030B screen (`camera/screen.md`); two image sensors (`camera/sensors.md`);
  thermal printer, bit-banged (`camera/printer.md`); power chip, battery, lamp and LED (`camera/power.md`).
- Seven keys (`camera/keys.md`): POWER, UP, DOWN left of the screen, BACK, M, PRINT right of it, SHUTTER on top. In code BACK is EXIT and M is MODE.
- Shared pins: PD13/PD15 are the sensors' I2C and the print head's clock and data; PA7 is the blue LED, the paper sensor and the UART's output.
  Our programs put the UART on no pin (`jt5295/src/console.rs`): their UART log is for the emulator only.
- A program started from the flash finds nothing set up. Every program's start does it when it is not done (`rust-sdk/jt5295/src/cold.rs`, suite `cold`);
  a printing program also calls `printhead::cold_setup` after `strobe_low`.
- Writing a program from nothing, in assembly: `soc/programs.md`; starting the RAM chip: `soc/ram.md`.
- The stock firmware: the map of its flash in `re/stock-flash.md`, its bootstrap in `re/bootstrap.md`, the addresses of its routines in `re/stock-routines.md`;
  what each page of the reference was read from: `re/reference-sources.md`.

## Talking to the camera

| State | USB identity | Notes |
|---|---|---|
| No usable card | `1908:3282` "GENERAL - AUDIO" | Webcam and microphone only: no way in from a normal computer |
| With a card it accepts | `0219:3280` "GENERAL - AUDIO" | Mass storage; accepts the vendor SCSI command `0xDA`. A 2 GB FAT32 card works, a 64 GB exFAT one did not |
| After `0xDA` | `1908:3319` "BLDR v1.00" | BootROM loader, screen black. Resets itself a few seconds after the last USB traffic |
| Our image running | `1908:3319` "JT5295 SDK Debug" | `cargo vpc apxd`, no root |

1. The owner starts the root broker once per work session: `cargo vpc broker` (asks for sudo). The other tools then run
   without sudo. It passes any SCSI command to those USB ids; it does not protect the flash.
2. Unmount the card, then `cargo vpc launch FILE.elf`, a build (`DIR/build/NAME.elf`) or `images/demo.elf` (`--dry-run` opens no USB).
   It uploads what is in the file and starts it, nothing else.
   It works from stock mode, from a running image of ours, or from the loader.
3. `cargo vpc apxd`: `info`, `logs`, `follow`, `keys [seconds]`, `read ADDR LENGTH [FILE]` (memory, hex), `reboot`.
   In Python only, `.venv/bin/python tools/apxd.py`: `call ADDR|FILE [VALUE...]` (runs a routine in the middle of any program of ours, one sent along
   included, and prints its r11; a program that hangs does not answer).
   `tools/camtest.py stay`: restarts the camera into the application's menu, not into `APPS/autostart.elf`.

Do not ask the loader for a USB string it lacks (string 3 passes its check but has no entry in its table: `docs/hardware/soc/bootrom.md`). The broker's `seen` does not
find a running image of ours (unexplained). USB trouble: end of [CAMERA-TESTS.md](CAMERA-TESTS.md).

## Building and checking

- Every image is run in the emulator first: each experiment folder has a `run_emu_checks.sh`. The library and its printer
  driver are tested in detail, in `rust-sdk/devices`; a sample program gets a short run to see that it works, no more (owner).
- There is no check of which registers an image writes, nor of its disassembly (owner's decision).
- **Run the checks on GitHub, not on the owner's Mac, which overheats** (owner): push a branch named `check/...`; it runs every
  suite, in two to three minutes (nothing for a change of notes only; by hand, `gh workflow run checks.yml`). Locally, only the one suite you need.
- **Do not let the checks hold work up** (owner): push once per finished piece of work (each push cancels the branch's run before
  it), and merge to main without waiting when the images have not changed or the new code has been seen working on the camera; the suites
  then run on the `check/...` branch after the merge and you fix what they find. Otherwise merge when green.
- **Everything on the camera is Rust, with no C and no Makefile** (owner), but the game of `doom/image/`, which is C on a Rust library (`rust-sdk/doom-platform`). `cargo vpc` builds, checks and launches: [tools/vpc/README.md](tools/vpc/README.md).
  A new program: copy `rust-sdk/example`. Drivers are polled by `apx::service()`; the one interrupt is timer 2's, which starts a picture at its moment (`jt5295/src/lcd.rs`, `starter`; never while a print runs, which waits for the screen first); what a driver must have called regularly it registers
  itself (`jt5295/src/service.rs`).
- Programs are **stripped ELF files, `NAME.elf`**: a build is in the program's `build/`, which Git ignores. Only the demo is
  kept in Git, `images/demo.elf`, put there by a copy; the web page has the others to download (not those that write the flash). They are made from the linker's output by
  `tools/vpc/src/program.rs`, which describes the format (`tools/program_file.py` still does it for the video clip). It is the only form programs are launched in. The linker's own output,
  with symbols, is `build/...-linked.elf`, a build product left out of Git (`.gitignore`). Source paths in our files are fine (owner); GitHub's checks build every
  program from its sources. Our names are in small letters (owner), but any case must work wherever a name is read. List:
  `rust-sdk/launcher/README.md`. `doom.wad` is the shareware game data (`doom.elf` reads it from `APPS` on the card); the owner agreed to publish it.
- Submodule: `apxtool` (unmodified, for the Python host tools).
- Compiler: `rust-sdk/toolchain`, not in Git: `cargo vpc setup` downloads it from this project's releases; `tools/build-toolchain.sh` builds it from its sources (on GitHub for macOS; on Linux, yourself: [README.md](README.md), "On Linux").
- `.venv/`: `uv venv .venv && uv pip install --python .venv/bin/python pyusb pyelftools`.
- The web page (https://code.jonathanperret.net/vision-print-cam/) is rebuilt and published from main by `.github/workflows/pages.yml`, from
  what is committed: it builds the programs there, DOOM too (`make -C doom/image`), so one that does not build stops the page; `emu/web/camera.png` is a picture of
  Julien Dorra's mock-up, third-party.

## Where things are

What ran on the real camera, when and with which build: [docs/history](docs/history/README.md). Marked here only where it has **not** run there.

| Path | What |
|---|---|
| `CAMERA-TESTS.md` | Tests to run on the camera, their precautions, and what to do when something goes wrong |
| `docs/history/` | What was tried, measured and decided, by folder; `AGENTS-2026-12-26.md` and `HISTORY.md` there are longer, older versions of this file; `rust/` the study of Rust on this CPU. Not instructions |
| **Host tools** `tools/` | `program_file.py` makes and shows program files, and puts in their picture for the launcher (`thumbnail.png` in the program's folder); `camusb.py` USB layer and broker; `ramlaunch.py` RAM launcher; `apxd.py` talks to a running image; `camtest.py` runs a test on it from the computer (keys, log, pictures of the screen; any program of ours); `camqueue/` the queue for the camera; `gaugetest.py` presses keys over USB, by changing the key table in the program's RAM, and measures the POWER gauge, nobody at the camera; `camput.py` puts files on the card of a camera that stays plugged in, while a program that offers it runs (`camera-app`); `camdump.py` read-only dump (its reader, third-party, in `flash-reader/`) |
| `emu/` | The emulator, native and in a web page. `vpcemu FILE.elf` for our programs; with no program it boots the flash, the stock firmware by default. No special cases for one program (owner). Its README lists the options, and what is measured, inferred or **invented** |
| `rust-sdk/jt5295/` | The drivers and the start-up code, one file for each peripheral; `examples/` tries each alone (emulator only) |
| `rust-sdk/fat/` | FAT12/16/32 and exFAT: read, write, format. Tested on the computer against a model, damaged volumes, power cuts and macOS's own tools; on the camera with FAT32 only |
| `tools/vpc/`, `tools/usb/` | `cargo vpc`; the USB tools in Rust (`launch`, `broker`, `apxd`, `camdump`), the ones to use. In Python only: `apxd.py call` |
| `dumps/` | `stock-flash.bin` (the restore image, sha256 `10a80f9b…987c`; original in `~/Backups/print-camera-211646/`) and `bootrom.bin` |
| **Rust** `rust-sdk/` | The drivers, libraries and programs. How Rust is compiled for this CPU: `tools/vpc/README.md` |
| `rust-sdk/apx/` | Our Rust library, on `jt5295` and `fat`: screen, keys (several at once: `multikeys`), sensors, printer, card, flash (read only), USB disk and webcam, JPEG both ways (`jpeg`), the microphone (`mic`) and AVI video (`avi`: recorder and player); tested by `media` in `devices`. Sensors: feature `camera` (`sensor` for a program with its own buffers). Printer: `printhead.rs`, feature `printer`. `apx.ld`: the one linker script of all the programs but the launcher (memory map at its top); `tools/`: checks of what is printed |
| `rust-sdk/launcher/` | Lists the card's `APPS` folder and starts programs; `re/video/MOV00001.AVI` starts it from the card alone. The kernel stays in RAM from `0x023f9000` while a program runs: POWER held 2 s (`apx::Board::quit_asked`, with a gauge on the screen; then `apx::exit()`) goes back to the list if `APPS/launcher.elf` is on the card, of the same build, and else turns the camera off. `camera-app` carries the kernel too (Applications): its programs come back to `APPS/camera.elf`, or restart the camera without one; started from the flash, they come back to the application there, unpacked again with a message on the screen and no restart (a loader of 8 KB at `0x023e9000`); the restarts: emulator only; a change to `kernel/` changes `launcher.elf`, the clip and `camera.elf` |
| `rust-sdk/demo/`, `preview-rs/`, `keymeasure/` | Demo; live preview; key ladder measurements |
| `rust-sdk/bracket/` | HDR photos: takes bursts at several exposures and HDR photos (`Camera::take_hdr`, `apx/src/hdr.rs`, feature `hdr`); `docs/history/bracket.md` has what the exposure registers do, measured. |
| Keys: calibration, detection | The camera application's settings, "Calibrate keys" (`camera-app/src/calibrate.rs` on `apx::calibrator`), write `/KEYS.CFG` on the card, which the driving games and DOOM read (`apx::multikeys::calibration`). That page has not run on the camera. **Which keys are down is decided in one place, `apx::decoder`; no program has its own** (owner) |
| `rust-sdk/compositor/`, `re/compositor.md` | Tries what the compositor, the rotation engine and the overlays can do, on the camera. What was found: `docs/hardware/soc/display.md` |
| `rust-sdk/romprobe/`, `re/bootrom-hidden.md` | Works out on the camera what the BootROM's hidden first KiB does, without reading it (`tools/romprobe.py`, `re/bootrom-hidden/`; listing in `listing.txt` there). `hand.py` there reads and writes the chip's registers on the camera from the computer. What was found, and the ROM addresses that must not be entered: `docs/hardware/soc/boot.md` |
| `rust-sdk/devices/` | Example using sensors, printer, card and flash together |
| `rust-sdk/camera-app/` | The camera's own application, the stock firmware's functions in Rust: photo, video, play back, applications, settings, USB disk, webcam. Meant to take the flash's place. What has not been tried on the camera: its README |
| `rust-sdk/pd1000/` | Pocket Dimensional 1000, port of Julien Dorra's own version for this camera (their commit `409d040`), with nothing of ours added to the game (owner) |
| `rust-sdk/drive/` | Sunday Drive, a 3D driving game, in French |
| `rust-sdk/windup/` | Windup Post, a game of parcels in a toy town seen from above, with pictures taken by the player and a printed sheet, in French or English |
| `rust-sdk/pagaille/` | La Grande Pagaille, races in odd vehicles on eight circuits, in French, in the spirit of Big Red Racing (1995). Not played on the camera yet |
| `rust-sdk/doom-platform/` | What a program in C needs, as a static library on `apx`; `platform.h` is the interface |
| **DOOM** `doom/image/` | An example program: a Makefile that builds it, and the data of the nine shareware levels for the card, from the owner's fork `Action_Digital_Kids_Camera_DOOM` (branch `original-wad`; not a submodule; **do not delete it**, it is the published image's GPL source). |
| **Analysis** `re/` | `prepare.py` regenerates the disassembly of this camera's firmware (`stock-211646.dis`); `calls.py`, `sensor/fn.py`, `sensor/sprs.py` search it. |
| `re/interrupts.md`, `re/keys/`, `re/sensor/`, `re/printer/` | Interrupts and CPU; key ladder; sensors; printer driver |
| `docs/web/` | Makes the web pages of the hardware reference (`build.py`), published with the emulator's page under `hardware/`; a dead link in `docs/hardware` stops it |
| `docs/hardware/` | **The hardware reference**: chip, registers, camera, pins, open questions, each fact with how it is known. A new hardware fact goes there and into the emulator, its story in `re/` (rule above); `check_registers.py` finds registers missing from it |
| `re/soc/` | matu6968's notes on the SoC, from two other cameras |
| `re/flash-id.md` | The stock firmware does not check the flash chip's ID |
| `re/usb-entry.md`, `re/video-parser.md`, `re/video-codelaunch.md` | Ways into the stock firmware: USB commands; an AVI file that overruns the video player and runs our code in RAM, from the card alone (works on the camera). `re/video/mkcodelaunch.py OUT.avi PROGRAM` makes one; `--on-play` starts the program when the clip is played, not when its page opens. Only the launcher fits in a clip: our other programs start at `0x02000000` (`rust-sdk/apx/apx.ld`; owner), below what the clip fills. Ready for a card: `re/video/MOV00001.AVI` (on-play, starts `rust-sdk/launcher`) |
| `apxtool/` | Third-party: the USB host library |

## Not done

- Putting the stock firmware back on a real camera.
- Whether the stock firmware can print a JPEG it did not take; what PE15 is (not the sensors, not the printer).
- Seen once, unexplained: after an image was sent back to the loader, the loader stayed for more than 4 s instead of resetting.
