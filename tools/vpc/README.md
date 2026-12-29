# vpc

Builds the camera's programs, checks them, and runs them. In Rust, with two dependencies (`png`, `zopfli`).

From the repository's folder (`vpc` is an alias in [.cargo/config.toml](../../.cargo/config.toml)):

```sh
cargo vpc setup                 # once: the compiler, from this project's releases, into rust-sdk/toolchain (macOS; Linux: see the top README)
cargo vpc build                 # all the programs; or `build demo drive`
cargo vpc run demo              # in the emulator: no window, ends after 10 s; its options may follow: --key 3:SHUTTER:0.3 --shot 4:x.png
cargo vpc run demo --camera     # on the camera, from RAM (`cargo vpc broker` must run)
cargo vpc size demo             # code, variables, heap left; --symbols: the biggest functions
cargo vpc test                  # the tests that run on this computer
cargo vpc                       # the other commands
```

In a program's folder, once `vpc` has been built by any of the above, `cargo build` and `cargo run` do the same for that program.

The emulator is built with `cd emu && cargo build --release -p vpcemu`.

## How it works

[rust-sdk/.cargo/config.toml](../../rust-sdk/.cargo/config.toml) names this program three times:

- **around rustc**: it adds the back end that goes through GCC, and corrects the processor in the object files that rustc writes itself.
  rustc does not know OpenRISC, so [the target file](../../rust-sdk/or1k-appotech-none.json) names another one in its place;
- **as the linker**: it calls GNU ld with [apx.ld](../../rust-sdk/apx/apx.ld), or the script that the program's `build.rs` gives; checks the
  result; then writes `build/NAME-linked.elf`, with the symbols, and `build/NAME.elf`, the program;
- **as the runner**: the emulator.

The back end, libgccjit, calls its GCC driver by name, and the driver looks for the assembler and the linker in `gcc-install/or1k-appotech-elf/bin` of the toolchain. "error
invoking gcc driver" means that `gcc-install/bin` is not on the PATH; a complaint of the computer's own compiler about an option, that the assembler is not there.

What is checked at each link: no undefined name, and the two clock changes whole in a line of the instruction
cache with the instructions tried on the camera. The kernel has [its own checks](src/check.rs).

A program can have two more files in its folder, for its speed: `code-inside.ld`, the functions it runs from on-chip RAM, and `code-order.ld`, the
order of the others in memory. [order.sh](../../rust-sdk/order.sh) makes them; with an order, the CPU's multiply and divide are also put in the
place of the calls to them. [drive](../../rust-sdk/drive/README.md) says what each step gives.

The format of a program is described in [program.rs](src/program.rs). `thumbnail.png` (96 x 72) in the program's folder becomes its picture on
the camera application's Applications page. The build ID is a checksum of the program itself: the same sources and compiler give the same one in the same folder. Another folder may put a few things in another order, and so change it.

`rust-sdk/` builds for the camera, so tests for this computer are started from the repository's folder.

A new program: start from one of [rust-sdk/examples](../../rust-sdk/examples), short programs for the screen, the keys, sound, photos, printing, files and the webcam; or from
[rust-sdk/example](../../rust-sdk/example), on the drivers alone. A program's name is given by `[[bin]]` in `Cargo.toml`.
