# The kernel: starting programs from the card, and coming back

The camera application (`../camera-app`) carries it. On its Applications page a program of the card's `APPS` folder is started; the kernel reads it into the application's place and
stays in the RAM meanwhile, 28 KB at the very top. At the program's end it brings the application back: from `APPS/camera.elf`, or from the flash if it was started from there.

**Back from a program**: hold POWER for one second (`apx::Board::quit_asked`: the picture closes into the eye of a face meanwhile, `../apx/src/hold.rs`). An application that came from the card or
over USB needs a copy of itself as `APPS/camera.elf` for this; without it, or if the card is out, the camera restarts with what its flash holds.

The card must be FAT32 or FAT16; FAT12 and exFAT are refused. Small and capital letters are the same everywhere: `demo.elf`, `DEMO.ELF`, `apps`.

**From the card alone, with the stock firmware in the flash**: `../../re/video/MOV00001.AVI` holds the application. Copy that to `VIDEO/MOV00001.AVI`, the programs and `camera.elf` to `APPS/`, then play
the clip in the camera's Play Back page. Made by `python3 tools/mkcodelaunch.py OUT.avi rust-sdk/camera-app/build/camera.elf --on-play` (`../../re/video-codelaunch.md`).
The [web page](https://code.jonathanperret.net/vision-print-cam/) has a clip and a `camera.elf` of the same build ("Programs for the camera").

It has been used on the camera with one 2 GB FAT32 card only. FAT16 and a card pulled out during a read have not been tried there.

## How it is made

All in Rust: the card's driver (`sd.rs` of `../jt5295`), FAT (`fat.rs`) and the programs' format (`elf.rs`, which the emulator uses too, and `app.rs`). A program is checked by the
same reading that loads it, only without putting the data in place.

It is a program of its own, linked by itself at a fixed address (`kernel.ld`): the link fails if it lacks anything, and `vpc` checks the
addresses it uses and the registers it writes. The application's `build.rs` has it built, and carries the result as data. The application's side of it is `../camera-app/src/kernel.rs`.

Memory, from the top of the RAM down:

| From | What |
|---|---|
| `0x023f9000` | kernel, 28 KB, to the end |
| `0x023eb000` | stack, 56 KB: the application's, then the kernel's, then the program's, then the kernel's again |
| `0x023e9000` | the loader (below), 8 KB |
| `0x02000000` | the application, then the program |

Starting a program: its file is checked whole and the application puts its hardware away; then the kernel leaves the USB, reads each piece of the
program from the card straight to its place, over the application, clears the memory the file asks to have cleared after it, and goes to the
entry point with the chip in the state every program is started in. If the card fails during that second reading, the camera restarts.

Going back:

1. When it starts a program, the kernel fills in its first 32 bytes (`record.rs`): a marker, the address to come back to, and a checksum of its code
   and constants.
2. The program checks these, puts its hardware away and jumps to that address: `apx::exit()` (`../apx/src/exit.rs`). If the marker or the checksum is wrong, it turns the camera off, as a program that was started
   over USB does.
3. The kernel clears its variables, takes the stack below it, and loads `APPS/camera.elf` with the code that loads any program, or the application in the flash (below).
4. The application asks the kernel whether it is back from a program, and opens its menu with Applications chosen.

If `camera.elf` is missing or damaged, or the card is out, the camera restarts. So a
program need only call `apx::exit()` in place of `apx::power_off()`, and leave the RAM from `0x023f9000` alone, which `../apx/apx.ld` sees to.
A program sent over USB after another was started from the list may still find the kernel in RAM, and then goes back too.

- The screen lights up only once the program has sent its first picture: the panel keeps the last one of the program before.
- A program may be anywhere in the RAM up to `0x023e9000`; one that has data or cleared variables from there up is refused (`KernelMemory`). None of ours has any.
- Memory a program uses but does not ask to have cleared (its stack, heap and picture buffers) holds whatever was there before.

### The loader

`src/flash.rs`, for which the kernel has no room: at `0x023e9000`, linked with the kernel but a file of their own
(`loader.bin`), which the application puts there when it starts a program. While the program
runs, the loader's checksum lies over the kernel's variables, of no use then. When the program ends, with POWER still down or not:

- the program leaves its last picture lit (`Record::says`, `../apx/src/exit.rs`): the face, its eye open;
- for the application in the flash (`HOME_FLASH`), the loader reads its file from `0x0e3000` as the starter does, 4 KB put in their place while the next arrive (18 MHz, then once more at 6 if the
  checksum is wrong), checks its checksum, and the kernel enters it with r7 = `SPIB`. The starter is not used. Anything wrong: a restart, through the starter;
- the application keeps that picture until its first (`lcd::already_up`), and does not set the panel up again.

A program whose stack is 64 KB, as before the loader had its place, writes over it; the checksum says so, and the return is then a restart.

## Checks

`./run_emu_checks.sh` builds the application, tests the kernel's code on this computer over some 500 cards and files (`tools/check_fat.py`:
FAT12/16/32, files in pieces, long names, damaged chains, damaged programs), then uses it in the emulator (`tools/check_emu.py`: programs
started and left, several in a row, the cases where the camera must restart or turn off, refused files, pictures, long names, names in capitals and in small letters, the clip; the screen must never come on with an old picture). The emulator's card is a model: it cannot show that
`sd.rs` suits a real card. The application's own checks have the return to the flash (`again`) and a card without `camera.elf` (`bare`).

## The programs

`cargo vpc build` gives each program's `build/NAME.elf`; `make -C doom/image` gives `doom.elf`, which needs `doom1.wad` beside it in `APPS`.
They are ordinary ELF files, as `readelf -hSlnW` shows, without symbols, and with a note: the camera they are for, a build ID and a
checksum of the whole file. [`vpc`](../../tools/vpc/README.md) makes them from what the linker wrote
(`build/...-linked.elf`, never in Git) and describes the format. The page lists any other `.elf` file too, and says when it does not start it.

A program's file can hold a picture of 96 x 72 pixels, which the page shows. It is
`thumbnail.png` in the program's folder; the build puts it in, or `cargo vpc thumbnail NAME.elf PICTURE` without building anything.
Without one the page shows the first letter of the name. It is the application that reads it (`../camera-app/src/thumbnail.rs`), 11 KB at the start of the file.

What was tried and measured, with dates and builds: [history](../../docs/history/launcher.md).
