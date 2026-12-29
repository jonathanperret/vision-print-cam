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

Two 211646 (both with flash chip `5e4015`) start `rust-sdk/camera-app` by themselves at power-on. In both the settings sector and the album are the stock ones.

| | The camera at hand | The one given away |
|---|---|---|
| Layout (`re/flash-replacement.md`) | 3 | 1 |
| Application's build | `dc9a14714a210133` | `23bc932089652388` |
| Starter, in `rust-sdk/flashboot/installed` | `flashboot-layout3.elf` | `flashboot.elf` |
| BACK held while the cable goes in | the BootROM's USB loader (camera) | very likely fails (`re/cold-start.md`: the loader's stack) |
| M held at power-on | nothing: there is no way to the stock firmware | the stock firmware, if POWER is let go early (camera) |
| `cargo vpc launch` from the application | works (camera) | does not reach the loader |

- **A third 211646** (chip `5e4015`, BootROM and flash as the published ones but for 6 bytes of the settings and the album's index; its dump: `~/Backups/print-camera-211646/dump-20261229-191344`)
  has layout 3 with application `dc9a14714a210133` (branch `check/new-year`) and the starter `flashboot-layout3.elf`: straight from stock by the first installer (layout 1, `~/Backups/print-camera-211646/installer.elf`),
  then the layout 3 installer in its two runs, without layout 2 (camera: each run read back; BACK held while the cable went in gave the loader; then a start from the flash, keys over USB).
- At hand, all seen on the camera: POWER held shows the face, then the menu opens out of its eye; a short tap shows nothing and it stays off; the cable alone shows
  the same.
- **When a program hangs or the application does not start**: unplug, hold BACK, plug in; the screen stays black and the loader (`BLDR v1.00`) waits for `cargo vpc launch`.
- The installer is started from the application's own list (`APPS/installer.elf`, USB cable in) or over USB. It, the restorer (**emulator only**), the starter and the notes: `rust-sdk/flashwrite`,
  `rust-sdk/flashboot`, `re/flash-replacement.md`. It writes layout 3, over the 2 too (camera), and replaces
  the starter with it. The starter it finds must be one it knows: any in layout 3, or the one that the camera at hand had in layout 2.
- The BootROM does not start from the card while the flash is valid (tried on the camera, by a restart and by a power-on).

## Not done

- Putting the stock firmware back on a real camera.
- Seen once, unexplained: after an image was sent back to the loader, the loader stayed for more than 4 s instead of resetting.
