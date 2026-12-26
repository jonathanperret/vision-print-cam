# Test programs

Needs `binutils-or1k-elf` (`apt-get update && apt-get install -y binutils-or1k-elf`), Python 3 with Pillow, and the emulator
(`cd emu && cargo build --release`).

    ./run-all.sh                     # build and run everything; output and screenshots in build/
    ./run.sh NAME [emulator options] # one program, NAME.S + lib.S + gfx.S
    ./build.sh NAME                  # build only: build/NAME.elf
    ./flash-boot.sh                  # build/flashimg.bin: header code, stage.S (starts the RAM chip), fmain.S

The options each program needs are in `run-all.sh`. `flash.S` writes the flash: emulator only. `printer.S` drives the print head and motor:
do not run it, or any of these, on a camera without reviewing it first.
