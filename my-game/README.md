# my-game: "Catch" for the Vision Print Camera (not working yet)

## Status

**Not a working game.** What was checked:

- `game.S` assembles and links with `binutils-or1k-elf` 2.42 (`build.sh`), into 1108 bytes.
- In the emulator (`vpcemu --ram ... --entry 2000000`) it runs: the frame sequence is sent, about 32 frames per emulated second, 127 frames in 4 s, 9,753,600 panel pixels.
- **The screen is black** (`shot3.png`). Checked since: the Y plane in memory after a run holds exactly the paddle and block (304 white bytes, the 40x6 and 8x8 rectangles), so the drawing is right. The panel receives the pixels (9,753,600 panel pixels in 4 s). Adding the commands `0x20` (not inverted) and `0x29` (display on) before the frame did not change the screen. The emulator's own demo (`images/demo.elf`) does show a picture, so the emulator's display path works. The cause is still not found.

What is in the code but unverified (it cannot be judged from a black screen):

- Keys: ADC channel 3 read on every frame, BACK (about 514) moves the paddle left, M (about 712) right.
- Game: a block falls 3 px per frame; caught when it overlaps the paddle (score +1), missed resets the score to 0. Next block from an xorshift generator.
- Pacing: timer 0 (32768 Hz) polled, a frame every 1024 steps (31 ms). **Polled, not a timer interrupt** as the brief asked: the interrupt set-up was not written.
- Picture: the compositor registers of `docs/hardware/camera/screen.md` ("A picture from start to end"), NV21 in the PSRAM, Y at `0x02100000`, C at `0x02130000` (grey).

Not done:

- **Best score saved to the memory card**: not written.
- **Sound**: not done.
- **Panel start-up on a real camera**: not written. The emulator starts a RAM program with the panel already set up; from flash the commands of `screen.md` "Set-up" would be needed first, and the backlight (PMIC register 0x54 bit 6).
- The score is not drawn on the screen.

## Build and run

    ./build.sh      # assembles, links, makes game.bin, runs vpcemu for 4 s and writes shot.png

Needs `apt install binutils-or1k-elf` and `emu/target/release/vpcemu` (`cargo build --release -p vpcemu` in `emu/`).
The program is loaded to `0x02000000`; the stack is at `0x02400000`.

## Sources

Only `docs/hardware/` and `emu/README.md` were read, as the brief asked. The emulator was built and run, its source not read.
