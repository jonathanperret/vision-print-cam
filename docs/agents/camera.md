# Working with the real camera

For a session that launches, tests or installs on the camera. Kept like [AGENTS.md](../../AGENTS.md): how things are now and how each fact was established, no dates or stories (those go in [docs/history](../history/README.md)).

## Rules

- **Nothing is written to the camera's flash without the owner's explicit go-ahead**, each time. What is there now: "Installed in the flash" below.
  A RAM launch disappears at power-off; a flash write does not.
  The stock firmware itself does write its settings sector, `0x1f8000`.
  **Our camera application writes too** (owner's decision: settings and calibration belong in the flash), in a camera with our starter: `0x1fa000..0x1fc000` only, when a setting changes, also when it was
  started from the RAM, and at its first start from the flash.
- **Launching on the camera** (`cargo vpc launch`) and unmounting its card first: no need to ask while the owner's broker (`cargo vpc broker`) is
  running (owner). If it is not running, ask. This covers RAM launches only, never a flash write.
- **One session at a time has the camera.** Before any USB contact with it, its card's disk included, take your turn with `tools/camqueue/camqueue.py`, and give it back after;
  no other tool checks. What needs the owner goes on its page too. How: [tools/camqueue/README.md](../../tools/camqueue/README.md).
- **Take pins and timings from this camera's own firmware**, not from the other boards. Do not launch
  the Vision or Silvergear builds on it "to see": this board has a print head and a motor, and a wrong
  pin assignment could energise them. The same goes for any example, launch or install script written for
  those cameras. **The Action Vision's camera path above all**: it pulses PD0, a motor phase on this board.
- **Do not interrupt a USB session with the loader half-way**, and do not unplug during one. A power
  cycle (unplug, off, on) usually starts what is in the flash again. When it does not (black screen, seen once), press the
  **reset button in its small hole** with a paperclip: that did it (`CAMERA-TESTS.md`, "Black screen").
- Unmount the camera's card (`diskutil unmountDisk`) before any USB session. Its contents are throwaway (owner): no need to ask or warn about them.
- Before code of yours drives a pin: [what not to touch](../hardware/camera/board.md). The printer and PE15 above all ([code.md](code.md), "Rules").
- The tests to run, their precautions, and what to do when something goes wrong: [CAMERA-TESTS.md](../../CAMERA-TESTS.md).

## Talking to the camera

| State | USB identity | Notes |
|---|---|---|
| No usable card | `1908:3282` "GENERAL - AUDIO" | Webcam and microphone only: no way in from a normal computer |
| With a card it accepts | `0219:3280` "GENERAL - AUDIO" | Mass storage; accepts the vendor SCSI command `0xDA`. A 2 GB FAT32 card works, a 64 GB exFAT one did not |
| After `0xDA` | `1908:3319` "BLDR v1.00" | BootROM loader, screen black. Resets itself a few seconds after the last USB traffic |
| Our image running | `1908:3319` "JT5295 SDK Debug" | `cargo vpc apxd`, no root |
| Our camera application, or a program with `apx::livedisk` | `1908:3316` "JT5295 SDK Camera and Disk" (`1908:3318` without the webcam) | Same, and its card is a disk named "Camera card": unmount it before a launch. A program that opens the Mac's cameras starts its sensor |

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
find a running image of ours (unexplained). USB trouble: end of [CAMERA-TESTS.md](../../CAMERA-TESTS.md).

## Installed in the flash

Three 211646 (all with flash chip `5e4015`) start `rust-sdk/camera-app` by themselves at power-on. The layout, the installer, and what of them has run on a camera: [re/flash-replacement.md](../../re/flash-replacement.md).
In each the settings sector and the album are its own stock ones.

- **The newest build installed** is `dc9a14714a210133`, with the starter kept as `rust-sdk/flashboot/installed/flashboot.elf`. Which one a camera has: `cargo vpc apxd info` on it.
- All seen on a camera: POWER held shows the face, then the menu opens out of its eye; a short tap shows nothing and it stays off; the cable alone shows
  the same; `cargo vpc launch` works from the application.
- **When a program hangs or the application does not start**: unplug, hold BACK, plug in; the screen stays black and the loader (`BLDR v1.00`) waits for `cargo vpc launch`.
  There is no way to the stock firmware.
- **The installer** (`rust-sdk/flashwrite`; how to build one: the page above, "An update") is started from the application's own list (`APPS/installer.elf`, USB cable in) or over USB. It says what it will write and
  waits for SHUTTER. Over an install it updates the program and, when it differs, the starter; stopped in the program, the camera waits in the USB loader.
- **Over the stock firmware** it installs in one run, with some seconds in which nothing starts: a camera that loses the cable and the battery then has to be opened. Check a new camera first: `cargo vpc camdump`
  (read only) gives its chip, and its BootROM and flash to compare with `dumps/`.
- **One camera has an earlier arrangement** and application `23bc932089652388`: there M held at power-on gives the stock firmware if POWER is let go early (camera), BACK while the cable goes in very likely fails
  (`re/cold-start.md`: the loader's stack), and `cargo vpc launch` from its application does not reach the loader. The installer takes it for a first install (emulator).
- The BootROM does not start from the card while the flash is valid (tried on the camera, by a restart and by a power-on).

## Not done

- Putting the stock firmware back on a real camera.
- The first install over the stock firmware in one run: the three cameras got there in more steps.
- Seen once, unexplained: after an image was sent back to the loader, the loader stayed for more than 4 s instead of resetting.
