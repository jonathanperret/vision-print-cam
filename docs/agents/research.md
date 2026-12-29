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
| `docs/hardware/` | **The hardware reference**: chip, registers, camera, pins, open questions, each fact with how it is known. A new hardware fact goes there and into the emulator, its story in `re/` (rule above); `tools/check_registers.py` finds registers missing from it, in what the BootROM, the stock firmware and our programs use (`cargo vpc build camera devices` first), and `tools/check_bootrom.py` what `soc/bootrom.md` leaves out |
| `docs/web/` | Makes the web pages of the hardware reference (`build.py`), published with the emulator's page under `hardware/`; a dead link in `docs/hardware` stops it, and so does what `tools/registers.py` finds |
| `docs/hardware/registers.toml`, `tools/registers.py` | **The registers' names**, one source: peripherals, each register's number, name, fields, how it is known. `python3 tools/registers.py write` writes from it the list's *Name* column, `soc/fields.md`, `soc/jt5295.inc` (the assembler's names, used by the pages' examples) and the emulator's `emu/core/src/regnames.rs`; with no argument it checks: source and list have the same registers and letters, the four are up to date, and a name written beside a number in a page or in the emulator's texts is that number's. A new register: a row in the list and an entry in the source, then `write`. The naming rules are in `docs/hardware/README.md`, "Names" |
| `tools/examples.py`, `tools/examples/` | **The reference's assembler examples, checked** (`python3 tools/examples.py`, about half a minute; on GitHub at each run of the checks, and for a change of a page of `docs/hardware` alone). *A block* is a fenced block with no language in a page of `docs/hardware`; each must have an entry in `tools/examples/blocks.toml`, under `PAGE#Heading`, saying what it is (the start-up, a fragment, a whole program with the block of its build commands, a template, commands, or text such as a list of writes), so a new block fails the check until it is entered, and a block of text that holds instructions fails too. *A fragment* is put where the start-up of `soc/programs.md` has its mark for the example (the tests add two macros behind the start-up's own: one keeps a word for the comparison, one ends the run) and built with that page's three commands at `0x02000000`; a whole program is built with the commands its own page gives, read from the page, and the sizes and addresses their comments state are compared. Every block is assembled and linked; a warning fails. *Run*: a block whose text says "run in an emulator" must be run by a test of `tools/examples/tests.py` that passes, in `vpcemu`, against what the page says it gives (the expected results are in the tests, beside the options that stand for the card, the sensor and the rest); "assembled, not run" is assembled only, and the entry's `status` must agree with the page's words. *Not assemblable as written*: `kind = "template"` with the line to leave out; the check lists them at each run (one: the `...` of "Building code for this CPU"). An example added or changed: the entry, a test if the page says it was run, and the status line in the page saying what was done. It needs `or1k-elf-as` (Debian's and Ubuntu's `binutils-or1k-elf`; where that is not installed, as on macOS, Docker running: it is used from an image made once from `tools/examples/binutils`; never our own toolchain, for the reference does not depend on the SDK, owner), the emulator built, and Pillow |
| `dumps/` | `stock-flash.bin` (the restore image, sha256 `10a80f9b…987c`; original in `~/Backups/print-camera-211646/`) and the BootROM: `bootrom.bin`, and `bootrom-hidden.bin`, its first KiB, which loads cannot read |
| **Analysis** `re/` | `prepare.py` regenerates the disassembly of this camera's firmware (`stock-211646.dis`); `calls.py`, `sensor/fn.py`, `sensor/sprs.py` search it. |
| `re/stock-flash.md`, `re/bootstrap.md`, `re/stock-routines.md` | The stock firmware: the map of its flash, its bootstrap read in full, the addresses of its routines |
| `re/interrupts.md`, `re/keys/`, `re/sensor/`, `re/printer/` | Interrupts and CPU; key ladder; sensors; printer driver |
| `re/soc/` | matu6968's notes on the SoC, from two other cameras |
| `re/flash-id.md` | The stock firmware does not check the flash chip's ID |
| `re/usb-entry.md`, `re/video-parser.md`, `re/video-codelaunch.md` | Ways into the stock firmware: USB commands; an AVI file that overruns the video player and runs our code in RAM, from the card alone (works on the camera). `tools/mkcodelaunch.py OUT.avi PROGRAM` makes one; `--on-play` starts the program when the clip is played, not when its page opens. Any program of ours fits: what the clip does not reach is copied into place by its stub (emulator). Ready for a card: `re/video/MOV00001.AVI` (on-play, starts `rust-sdk/camera-app`) |
| `rust-sdk/compositor/`, `re/compositor.md` | Tries what the compositor, the rotation engine and the overlays can do, on the camera. What was found: `docs/hardware/soc/display.md` |
| `rust-sdk/unchecked/` | Measures on this camera what the reference has from other cameras only (O). Not run on the camera yet |
| `re/bootrom-hidden.md` | How it was worked out on the camera what the BootROM's hidden first KiB does, without reading it (the program and its script are in Git only, as said there; `re/bootrom-hidden/`; listing in `listing.txt` there). `hand.py` there reads and writes the chip's registers on the camera from the computer. What was found, and the ROM addresses that must not be entered: `docs/hardware/soc/boot.md` |

## Not done

- Whether the stock firmware can print a JPEG it did not take; what PE15 is (not the sensors, not the printer).
