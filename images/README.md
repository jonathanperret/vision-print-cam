# A program already built

`demo.elf`, built from [rust-sdk/demo](../rust-sdk/demo), is here to try the emulator or the camera without compiling a program:

- in the emulator, once it is built (`cd emu && cargo build --release -p vpcemu`), from the repository's folder:
  `emu/target/release/vpcemu images/demo.elf --shot 4:demo.png`;
- on the camera, from its RAM: `cargo vpc launch images/demo.elf` (with `cargo vpc broker` running).

The other programs, DOOM included, can be downloaded from [the web page](https://code.jonathanperret.net/vision-print-cam/), under "Programs for
the camera", or built: `cargo vpc build`.

A build does not change this file. To put a new one here: `cargo vpc build demo && cp rust-sdk/demo/build/demo.elf images/`.
