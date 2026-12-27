# The launcher

Lists the programs (`.elf` files) in the memory card's `APPS` folder and starts the chosen one. The launcher itself is `build/launcher.elf`.

UP and DOWN choose (held: go on), SHUTTER or M starts, BACK reads the card again, POWER held 1 s turns the camera off (with a computer on the cable it only looks off and stays on USB, as every program's: `apx::power_off`).
`APPS/AUTOBOOT.TXT` naming a file starts it after three seconds unless a key is pressed. The card is only read. Small and capital letters are
the same everywhere: `demo.elf`, `DEMO.ELF`, `apps`, `autoboot.txt`.

The camera application (`../camera-app`) carries this kernel too and starts programs with it, from its Applications page; those
come back to `APPS/camera.elf`, or to the launcher if the card does not have it, or restart without either; the application in the
flash is unpacked again from there, or restarted if that fails (the record's last word, `record.rs`; "The loader" below).

**Back from a program** (the picture closes into the eye of a face meanwhile, but in this list, which has no memory for it: `apx::Board::quit_asked`, `../apx/src/hold.rs`; DOOM has its own copy; not in `hello`, which does not use our
library): hold POWER for one second, then let go. The list returns about a second later, on the same program (1.0 s in the
emulator, whose card timing is invented). This needs a copy of `build/launcher.elf` as `APPS/launcher.elf`, also when the launcher itself was started
from the clip or over USB, and of the same build as the one that was started; the list does not show it. Without it, the camera turns off instead.

The card must be FAT32 or FAT16; FAT12 and exFAT are refused. Names are shown as the computer that filled the card gave them, long names
included, and `AUTOBOOT.TXT` may hold the long name (in UTF-8) or the short one. A name too wide for its line ends in `...`. The letters are
those of plain English: accented Latin letters lose their accent, other characters show as `?`.

- **From the card alone**: `../../re/video/MOV00001.AVI` holds it. Copy that to `VIDEO/MOV00001.AVI`, the programs and `launcher.elf` to `APPS/`, then play
  the clip in the camera's Play Back page. Made by `python3 tools/mkcodelaunch.py OUT.avi rust-sdk/launcher/build/launcher.elf --on-play`.
  The [web page](https://code.jonathanperret.net/vision-print-cam/) has a clip and a `launcher.elf` of the same build ("Programs for the camera").
- **Over USB**: [`cargo vpc launch`](../../tools/vpc/README.md) with `rust-sdk/launcher/build/launcher.elf`.

It has been used on the camera with one 2 GB FAT32 card only. FAT16, `AUTOBOOT.TXT` and a card pulled out during a read have not been tried there.

## The kernel

`kernel/` is the only part of the launcher that reads the card, all in Rust: the card's driver (`sd.rs` of `../jt5295`), FAT (`fat.rs`) and the programs' format
(`elf.rs`, which the emulator uses too, and `app.rs`). The menu lists, checks and starts programs with its functions, so what is shown is what is started. A program is checked by the
same reading that loads it, only without putting the data in place.

It is a program of its own, linked by itself at a fixed address: the link fails if it lacks anything, and `vpc` checks the
addresses it uses and the registers it writes. Its file is then put in the launcher as it is.

Memory (`launcher.ld`), all at the top of the RAM:

| From | What | In `launcher.elf` |
|---|---|---|
| `0x023f9000` | kernel, 28 KB, to the end (about 27 KB used, 23.8 of them in the file) | yes |
| `0x023e9000` | stack, 64 KB: the menu's, then the kernel's, then the program's, then the kernel's again. A program made since 2026-12-25 uses the upper 56 KB only: the loader may be below | no |
| `0x023b3000` | menu | yes |
| `0x02327000` | variables, screen buffers, then the heap | no, but the variables are cleared |

Starting a program: its file is checked whole and the menu turns the screen off; then the kernel leaves the USB, reads each piece of the
program from the card straight to its place, over the menu if need be, clears the memory the file asks to have cleared after it, and goes to the
entry point with the chip in the state every program is started in. If the card fails during that second reading, the camera restarts with the stock firmware.

The kernel stays in RAM while the program runs; the menu does not. Going back:

1. When it starts a program, the kernel fills in its first 32 bytes (`record.rs`): a marker, the address to come back to, and a checksum of its code
   and constants.
2. The program checks these, puts its hardware away and jumps to that address: `apx::exit()` (`../apx/src/exit.rs`). If the marker or the checksum is wrong, it turns the camera off, as a program that was started
   over USB does.
3. The kernel clears its variables, takes the stack below it, and loads `APPS/launcher.elf` with the code that loads any program. It does not
   write over itself: what it has in RAM counts in the file's checksum in place of the file's own copy of it, so a launcher with another kernel is refused as
   damaged.
4. The menu asks the kernel whether it is back from a program, and which: it selects that one, and does not look at `AUTOBOOT.TXT`.

If `launcher.elf` is missing, damaged or has another kernel, or the card is out, the camera turns off: the screen is dark by then. So a
program need only call `apx::exit()` in place of `apx::power_off()`, and leave the RAM from `0x023f9000` alone, which `../apx/apx.ld` sees to.
A program sent over USB after the launcher has run may still find the kernel in RAM, and then goes back to it too.

- The screen is dark while a program loads.
- The screen lights up only once the program has sent its first picture: the panel keeps the last one of the program before.
- A program may be anywhere in the RAM up to `0x023e9000`, where the stack starts; one that has data or cleared variables from there up is refused ("Needs the launcher's
  memory"). None of ours has any.
- Memory a program uses but does not ask to have cleared (its stack, heap and picture buffers) holds whatever was there before.

### The loader

`kernel/src/flash.rs` and `screen.rs`, for which the kernel has no room: 7 KB at `0x023e9000`, linked with the kernel but a file of their own
(`loader.bin`), which only the camera application carries and puts there when it starts a program, with a message for the screen. While the program
runs, that message and the loader's checksum lie over the kernel's variables, of no use then. When the program ends, with POWER still down or not:

- the program leaves its last picture lit (`Record::says`, `../apx/src/exit.rs`), and the kernel puts the message over its middle;
- for the application in the flash (`HOME_FLASH`), the loader reads its file from `0x0e3000` as the starter does, 4 KB put in their place while the next arrive (18 MHz, then once more at 6 if the
  checksum is wrong), checks its checksum, and the kernel enters it with r7 = `SPIB`. The starter is not used. Anything wrong: a restart, through the starter;
- the application keeps the message until its first picture (`lcd::already_up`), and does not set the panel up again.

A program made before, whose stack is 64 KB, writes over the loader; the checksum says so, and the return is a restart as before.

## Checks

`./run_emu_checks.sh` builds the launcher, tests the kernel's code on this computer over some 500 cards and files (`tools/check_fat.py`:
FAT12/16/32, files in pieces, long names, damaged chains, damaged programs, the way back), then uses it in the emulator (`tools/check_emu.py`: three programs
started, left with POWER and another started, four in a row, the cases where the camera must turn off, refused files, `AUTOBOOT.TXT`, long names, names in capitals and in small letters, the clip; the screen must never come on with an old picture). The emulator's card is a model: it cannot show that
`sd.rs` suits a real card.

The letters are Aileron Regular (CC0, from Pillow), made into `src/font.rs` by `tools/gen_font.py`.

## The programs

`cargo build` in each program's folder gives `build/NAME.elf`: `hello` (`example`), `demo`, `previewr` (`preview-rs`), `devices`, `camera` (`camera-app`), `pd1000`,
`drive`, `windup` and `pagaille`; `make -C doom/image` gives `doom.elf`, which needs `doom1.wad` beside it in `APPS`. All but `previewr` are on
the web page, to download.

They are ordinary ELF files, as `readelf -hSlnW` shows, without symbols, and with a note: the camera they are for, a build ID and a
checksum of the whole file. [`vpc`](../../tools/vpc/README.md) makes them from what the linker wrote
(`build/...-linked.elf`, never in Git) and describes the format. The menu lists any other `.elf` file too, and says why it does not start it.
A program does not have to be in small letters or have a short name.

A program's file can hold a picture of 96 x 72 pixels, which the list shows at half size and the page before the start whole. It is
`thumbnail.png` in the program's folder; the build puts it in, or `cargo vpc thumbnail NAME.elf PICTURE` without building anything.
Without one the list shows the first letter of the name. It is the menu that reads it (`src/thumbnail.rs`), 11 KB at the start of the file: the kernel
is the same as before the pictures, so a launcher and programs from before and after work together. Up to 32 programs have their picture in the list.

What was tried and measured, with dates and builds: [history](../../docs/history/launcher.md).
