# Snake for the Vision Print Camera 211646

A game of Snake for the camera's own screen, written in OpenRISC assembly from the hardware reference
([docs/hardware](../docs/hardware/README.md)). It runs in the emulator ([emu/README.md](../emu/README.md)). It is
**not run on a real camera** (see "Not done").

![The title screen](screenshots/01-title.png)

## What works

- **The screen**: the picture is drawn by the program, 320 x 240, one frame per pass of the main loop, sent to the
  panel through the compositor, with the set-up of [camera/screen.md](../docs/hardware/camera/screen.md).
- **The keys**: UP, DOWN, BACK and M turn the snake up, down, left and right (a turn straight back on itself is
  ignored). SHUTTER starts a game, and starts again after a game over. PRINT does nothing.
- **The pace**: a timer interrupt (timer 1, 50 times a second, [timers.md](../docs/hardware/soc/timers.md),
  [interrupts.md](../docs/hardware/soc/interrupts.md)) counts the ticks and reads the keys. The snake moves every
  6 ticks, about 8 cells a second, whatever the speed of the picture.
- **The score**: the score (food eaten) and the best score are on the bottom line of the screen. The yellow cell is the food.
  The snake dies at the wall or when its head runs into its own body; it may move into the cell its tail is
  leaving.
- **The best score on the memory card**: at a game over with a score above the best, `SCORE.TXT` (in the
  card's root directory) is written with the new best, as `006` and a line end. The next run reads it back and shows
  it as BEST. The card is read and written through the SD controller ([sd.md](../docs/hardware/soc/sd.md)), with FAT16 or
  FAT32 volumes (a boot sector, or a first partition).
- **No card**: the game plays, and at a game over the screen says NO CARD.

## What does not work, or is not done

- **Not run on a camera.** The start is the one of a program loaded over USB ([programs.md](../docs/hardware/soc/programs.md)),
  which the emulator takes as a model of. Nothing is written to the flash.
- **Sound**: none (the bonus).
- **POWER** is not used. Holding it switches the camera off, as in most programs ([keys.md](../docs/hardware/camera/keys.md#traps)).
- **Only SHUTTER starts** a game: a direction key on the title screen does nothing.
- **The card**: tested only with the emulator's card, which is the reference's own reading of the controller and is
  **invented** there (its page says so). A volume with fewer than 4085 clusters (FAT12) is refused, and the game then
  says NO CARD. On FAT32 the root directory is searched in its first cluster only, and the score file is one sector, 512 bytes
  long. The save is at a game over only; if the card is taken out at that moment the screen says NOT SAVED.
- **Self-collision** was tested by a state written into the emulator (a snake of nine cells whose body lay ahead of its
  head), not by a game played into its own body with the keys. The wall collision was played.
- **Keys**: read every 20 ms; a press is taken after three readings in a row (about 60 ms). Presses shorter than that
  are not seen.

## Build and run

Needs the OpenRISC binutils (`binutils-or1k-elf`, Debian and Ubuntu), `dosfstools` (for the card tests) and the
emulator (built from [emu/](../emu/README.md): `cargo build --release -p vpcemu`, in `emu/`).

    ./tools/build.sh snake          # build/code.bin (to 0x02000000) and build/bytes.bin (to 0x02008000)

    ../emu/target/release/vpcemu --ram 02000000:build/code.bin --ram 02008000:build/bytes.bin --entry 02000000 \
        --seconds 10 --shot 9:shot.png
    # keys: --key 0.5:SHUTTER:0.15 --key 1.0:UP:0.1 ...   (names: UP DOWN BACK M SHUTTER PRINT POWER)

With a card (a FAT volume, made with `mkfs.fat`; the program writes to it and `--sd-out` keeps the result):

    mkfs.fat -F 16 -C card.img 65536
    ../emu/target/release/vpcemu --ram 02000000:build/code.bin --ram 02008000:build/bytes.bin --entry 02000000 \
        --sd card.img --sd-out card2.img --key 0.5:SHUTTER:0.15 --seconds 30
    # the next run: --sd card2.img

`tools/card-test.sh` does the whole card test: a game that eats one food and runs into the wall saves 1 on a FAT16
card and on a FAT32 card; `fsck.fat` checks each; a second run shows the score read back.

## Screenshots from the emulator

| | |
|---|---|
| ![Playing: a four-cell snake and the food](screenshots/02-playing.png) | ![Game over, the score saved](screenshots/03-game-over-saved.png) |
| The game in play: SCORE 001 | Game over: the new best (001) is saved to `SCORE.TXT` |
| ![The next run: BEST read from the card](screenshots/04-next-run-reads-best.png) | ![No card: the game plays, the score is not saved](screenshots/05-no-card.png) |
| The next run on the same card: BEST 001 read back | No card: NO CARD at the game over |

## How it is made

`snake.S` is one assembly file of about 1,900 lines with comments (`build/code.bin` is about 9.6 KB, the tables 0.5 KB).

- **Start.** The start of [programs.md](../docs/hardware/soc/programs.md#a-first-program) and the picture program of
  [screen.md](../docs/hardware/camera/screen.md#the-program): watchdog, pins, instruction cache, CPU clock 96 to 144 MHz,
  the panel's reset line and commands. The data cache is left off, as a program is entered.
- **Memory** (PSRAM, `0x02000000` up): code at `0x02000000`, tables and the strings at `0x02008000`, the picture
  (NV21) at `0x02100000` and `0x02200000`, variables at `0x02300000`, the snake as a ring of cell numbers at
  `0x02301000`, the card's sector buffers at `0x02302000` and up.
- **Timer and keys.** Timer 1, divider 64, period 44999: 50 interrupts a second, vector `0x50` at base 0 through a
  one-word stub. The handler reads the keys from the ADC (channel 3, the resistor ladder, [keys.md](../docs/hardware/camera/keys.md)),
  takes a key after three readings in a row, and sets the direction or the start flag. The main loop does the steps
  and draws.
- **Picture.** Each pass: clear the planes, paint the snake and the food as 10 x 10 cells (luma and 2 x 2 colour), write
  the text in a 3 x 5 font at scale 2 or 4, send the window commands `2a`, `2b`, `2c` and the frame. The planes are
  only written between frames.
- **Card.** [sd.md](../docs/hardware/soc/sd.md): the set-up and the identification, reads and writes of one sector with
  the DMA, the busy wait after a write, then the FAT: boot sector (or first partition), the root directory, the FAT
  (both copies), and for FAT32 the FSINFO free count. A new file takes the first free cluster and the first free
  directory entry.

## Testing

- `tools/card-test.sh`: the card test above (FAT16 and FAT32), with `fsck.fat` after each run.
- Done by hand with the emulator's screenshots: the title; a game with steering (DOWN, BACK, UP, M); eating; the
  wall; the self-collision (injected state); the restart; the no-card path; a 30-second session of random keys with no
  emulator complaint, no CPU stop and no watchdog reset.
