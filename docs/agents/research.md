# Research, the hardware reference and the emulator's model

For a session that analyses the stock firmware or the hardware, or changes what the reference or the emulator says of them. Kept like [AGENTS.md](../../AGENTS.md): how things are now and how each fact was established, no dates or stories (those go in [docs/history](../history/README.md)).

## Rules

- **The hardware reference (`docs/hardware/`) and the emulator are updated together** (owner): a hardware fact learned or corrected goes into both in the same piece of work,
  the emulator with a test of it; if it cannot be modelled, `emu/README.md` says so. **The reference is not a journal**: it holds only the latest state of the knowledge, so replace what was wrong or
  open instead of adding to it, with no dates, attempts or "before". How a fact was found goes in `re/`.
- **The reference stands on its own** (owner): it names no program, driver or tool of ours and no place in the stock firmware, and assumes nothing of what is in the flash; the BootROM, which cannot change, is the one exception, and is described on its own. Nothing in `re/` is required reading: sources go in the "Sources" line at the foot of a page, and what each page was read from in `re/reference-sources.md`.
- **The stock firmware is the reference** for how a peripheral is driven, before the notes in `re/soc/`, which are partly guesses (owner).
- `dumps/stock-flash.bin` is public on the owner's decision; its 38 JPEGs are firmware artwork. A dump taken after photos were
  stored on the flash may hold them: look before committing a new one.
- Anything tried on the camera: [camera.md](camera.md) first.

## Where things are

| Path | What |
|---|---|
| `docs/hardware/` | **The hardware reference**: chip, registers, camera, pins, open questions, each fact with how it is known. A new hardware fact goes there and into the emulator, its story in `re/` (rule above); `check_registers.py` finds registers missing from it |
| `docs/web/` | Makes the web pages of the hardware reference (`build.py`), published with the emulator's page under `hardware/`; a dead link in `docs/hardware` stops it, and so does what `tools/registers.py` finds |
| `docs/hardware/registers.toml`, `tools/registers.py` | **The registers' names**, one source: peripherals, each register's number, name, fields, how it is known. `python3 tools/registers.py write` writes from it the list's *Name* column, `soc/fields.md`, `soc/jt5295.inc` (the assembler's names, used by the pages' examples) and the emulator's `emu/core/src/regnames.rs`; with no argument it checks: source and list have the same registers and letters, the four are up to date, and a name written beside a number in a page or in the emulator's texts is that number's. A new register: a row in the list and an entry in the source, then `write`. The naming rules are in `docs/hardware/README.md`, "Names" |
| `dumps/` | `stock-flash.bin` (the restore image, sha256 `10a80f9b…987c`; original in `~/Backups/print-camera-211646/`) and the BootROM: `bootrom.bin`, and `bootrom-hidden.bin`, its first KiB, which loads cannot read |
| **Analysis** `re/` | `prepare.py` regenerates the disassembly of this camera's firmware (`stock-211646.dis`); `calls.py`, `sensor/fn.py`, `sensor/sprs.py` search it. |
| `re/stock-flash.md`, `re/bootstrap.md`, `re/stock-routines.md` | The stock firmware: the map of its flash, its bootstrap read in full, the addresses of its routines |
| `re/interrupts.md`, `re/keys/`, `re/sensor/`, `re/printer/` | Interrupts and CPU; key ladder; sensors; printer driver |
| `re/soc/` | matu6968's notes on the SoC, from two other cameras |
| `re/flash-id.md` | The stock firmware does not check the flash chip's ID |
| `re/usb-entry.md`, `re/video-parser.md`, `re/video-codelaunch.md` | Ways into the stock firmware: USB commands; an AVI file that overruns the video player and runs our code in RAM, from the card alone (works on the camera). `re/video/mkcodelaunch.py OUT.avi PROGRAM` makes one; `--on-play` starts the program when the clip is played, not when its page opens. Only the launcher fits in a clip: our other programs start at `0x02000000` (`rust-sdk/apx/apx.ld`; owner), below what the clip fills. Ready for a card: `re/video/MOV00001.AVI` (on-play, starts `rust-sdk/launcher`) |
| `rust-sdk/compositor/`, `re/compositor.md` | Tries what the compositor, the rotation engine and the overlays can do, on the camera. What was found: `docs/hardware/soc/display.md` |
| `rust-sdk/romprobe/`, `re/bootrom-hidden.md` | Works out on the camera what the BootROM's hidden first KiB does, without reading it (`tools/romprobe.py`, `re/bootrom-hidden/`; listing in `listing.txt` there). `hand.py` there reads and writes the chip's registers on the camera from the computer. What was found, and the ROM addresses that must not be entered: `docs/hardware/soc/boot.md` |

## Not done

- Whether the stock firmware can print a JPEG it did not take; what PE15 is (not the sensors, not the printer).
