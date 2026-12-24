# The launcher

Lists the programs (`.elf` files) in the memory card's `APPS` folder and starts the chosen one. The launcher itself is `build/launcher.elf`. It replaces the SDK's C
example `sd-boot`.

UP and DOWN choose (held: go on), SHUTTER or M starts, BACK reads the card again, POWER held three seconds turns the camera off.
`APPS/AUTOBOOT.TXT` naming a file starts it after three seconds unless a key is pressed. The card is only read. Small and capital letters are
the same everywhere: `demo.elf`, `DEMO.ELF`, `apps`, `autoboot.txt`.

The card must be FAT32 or FAT16; FAT12 and exFAT are refused. Names are shown as the computer that filled the card gave them, long names
included, and `AUTOBOOT.TXT` may hold the long name (in UTF-8) or the short one. A name too wide for its line ends in `...`. The letters are
those of plain English: accented Latin letters lose their accent, other characters show as `?`.

- **From the card alone**: `../../re/video/MOV00001.AVI` holds it. Copy that to `VIDEO/MOV00001.AVI`, the programs to `APPS/`, then play
  the clip in the camera's Play Back page. Made by `python3 re/video/mkcodelaunch.py OUT.avi rust-sdk/launcher/build/launcher.elf --on-play`.
- **Over USB**: `tools/ramlaunch.py rust-sdk/launcher/build/launcher.elf`.

Ran on the camera (2026-12-24, build `375b02571cae286a`), over USB and from the clip, with one 2 GB FAT32 card: all eight programs read with the right
checksum, `demo` under a long name, `doom` and `DRIVE.ELF` started. The build before it, with the same card code, reported "no card" when the card was pulled out and listed the
programs again once it was back. Not tried on the camera: other cards, FAT16, `AUTOBOOT.TXT`, a card pulled out during a read. The list moves at 30 frames per second, with 23 ms of work each, 14 of them the conversion of the picture (`tools/apxd.py logs` gives the
same figures on the camera). Whole files are checked while the list is on the screen and nothing moves.

## The kernel

`kernel/` is the only part of the launcher that reads the card, all in Rust: the card's driver (`sd.rs`), FAT (`fat.rs`) and the programs' format
(`elf.rs`, which the emulator uses too, and `app.rs`). The menu lists, checks and starts programs with its functions, so what is shown is what is started. A program is checked by the
same reading that loads it, only without putting the data in place.

It is a program of its own, linked by itself at a fixed address: the link fails if it lacks anything, and `tools/check_kernel.py` checks the
addresses it uses and the registers it writes. Its file is then put in the launcher as it is.

Memory (`launcher.ld`), all at the top of the RAM:

| From | What | In `launcher.elf` |
|---|---|---|
| `0x02358000` | heap, screen buffers | no |
| `0x023bc000` | menu and SDK | yes |
| `0x023f2000` | kernel, 24 KB | yes |
| `0x023f8000` | stack, 32 KB, to the end | no |

Starting a program: its file is checked whole and the menu turns the screen off; then the kernel leaves the USB, reads each piece of the
program from the card straight to its place, over the menu if need be, clears the memory the file asks to have cleared after it, and goes to the
entry point with the chip as the SDK's `apx_app_launch` left it. There is no way back: if the card fails during that second reading, the camera restarts with the stock firmware.

- The screen is dark while a program loads.
- A program may be anywhere in the RAM up to `0x023f2000`; one that has data or cleared variables from there up is refused ("Needs the launcher's
  memory"). None of ours has any.
- Memory a program uses but does not ask to have cleared (its stack, heap and picture buffers) holds whatever was there before.

## Checks

`./run_emu_checks.sh` builds the launcher, tests the kernel's code on this computer over some 500 cards and files (`tools/check_fat.py`:
FAT12/16/32, files in pieces, long names, damaged chains, damaged programs), then uses it in the emulator (`tools/check_emu.py`: each program in Git
started, refused files, `AUTOBOOT.TXT`, long names, names in capitals and in small letters, the clip). The emulator's card is a model made from the SDK's driver: it cannot show that
`sd.rs` suits a real card; the camera did, for one card (above).

The letters are Aileron Regular (CC0, from Pillow), made into `src/font.rs` by `tools/gen_font.py`.

## The programs

Each program's `make` gives `build/NAME.elf`: `hello` (`example`), `demo`, `previewr` (`preview-rs`), `keys` (`keymeasure`), `devices`, `camera` (`camera-app`), `pd1000`,
`drive` and `windup`; `doom/image/` has `doom.elf`, which holds the game data. All but `previewr` are in Git.

They are ordinary ELF files, as `readelf -hlnW` shows, without symbols or sections, and with a note: the camera they are for, a build ID and a
checksum of the whole file. [tools/program_file.py](../../tools/program_file.py) makes them from what the linker wrote
(`build/...-linked.elf`, never in Git) and describes the format. The menu lists any other `.elf` file too, and says why it does not start it.
A program does not have to be in small letters or have a short name.

## Starting at power-on (removed)

A hook in the flash that started the C launcher from the card at power-on, or else the stock firmware, was built and tried in the emulator
only. It is in Git up to commit `08c640c`, in `sdboot/` (`README.md`: the design, the free flash space, the recovery). It needs a launcher
that can start cold, which this one cannot. The SD driver's pins and the stock firmware's own updater are described in
`re/sd-pins.md` and `re/stock-updater.md`.
