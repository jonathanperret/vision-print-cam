# my-game: status

**No game yet. Nothing here runs, and there are no emulator screenshots.**

## What works

- The emulator builds from source: `cd emu && cargo build --release -p vpcemu` (about 10 s, no downloads).
- `vpcemu` with no arguments lists its options.

## What does not work

- **No program is written.** The task was limited to `docs/hardware/` and `emu/README.md`, and it had about 15 minutes.
- **No assembler or compiler for this CPU is installed here.** `docs/hardware/soc/programs.md` says to use GNU binutils
  `or1k-elf` (2.42), which is not installed, and it describes a big-endian build with byte swapping for a little-endian CPU.
  Using it would need that toolchain or a hand-written assembler.
- **Not done:** drawing to the screen, reading the keys, the timer interrupt, and saving the best score to the card.
  Each would need its register sequence worked out from `docs/hardware/`, which was not finished.

## What I would do next

1. Install `or1k-elf` binutils, or write a small assembler that follows the byte-swap rule in `programs.md`.
2. Write a first program that only fills the screen. Get the panel and pixel format from `docs/hardware/soc/display.md` and `camera/screen.md`.
3. Add keys (`camera/keys.md`), then a timer interrupt for the game tick (`soc/timers.md`, `soc/interrupts.md`).
4. Add the score on the card (`soc/sd.md`, `camera/flash.md`) last. The emulator's card is invented (`emu/README.md`), so a saved score there only shows the code is consistent.
5. Write the ELF file with the `VPCAM` note (`programs.md`, "A file for a program"). The emulator refuses files without it.

## Side note

While checking the emulator, I ran `vpcemu` with no arguments. That started the stock firmware from `dumps/` for a moment. No program from the repository was run, and nothing was written to a camera.
