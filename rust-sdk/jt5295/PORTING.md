# Replacing the C SDK: how the work is shared (temporary file)

Goal (owner, 2026-12-24): the whole C SDK (`appotech-sdk`) and its tooling replaced by Rust. The C SDK is one reverse-engineered approach, partly made up;
**the absolute reference is the stock firmware**. "Don't be too cautious."

## Reading
- `AGENTS.md` first (rules, hardware). C sources: `/Users/jonathanperret/Documents/projects/vision-print-cam/appotech-sdk/` (`src/`, `boards/vision-211646/`,
  `research/*.md`), **read only**. Stock firmware: `/Users/jonathanperret/Documents/projects/vision-print-cam/re/stock-211646.dis` (search it with `re/calls.py`), notes in `re/`.
- `rust-sdk/jt5295/src/`: the base is written and runs (spr, cache, time, service, console, clock, exception, pm, end, heap, rt, global). Use it; do not
  duplicate it. If it is wrong or lacks something, fix it and say so in your report.

## How
- A native Rust driver, not a transliteration: no C ABI, no `apx_` names, no `extern "C"` exports, no options for other boards, no JSON commands of the debug link.
  Keep only what `rust-sdk/apx` and the programs use. For each register sequence compare the C with the stock firmware; where they differ, follow the stock firmware unless a comment
  or note says the difference was measured on the camera. Give stock addresses in short comments. Say in your report what differed.
- State in a `Global<...>`; registration with `service::on_poll / on_stop / on_waiting / on_close` in the driver's start, not weak symbols. No new crates.io dependencies
  in `jt5295`. No unaligned loads or stores: the CPU skips them silently (byte slices are fine).
- Then convert the `apx` files you own from `apx_sys`/`extern "C"` to `jt5295`, keeping `apx`'s public API unless you see a clear improvement. `apx` will not compile until all are converted
  and merged; read your file over carefully instead, and test through `jt5295`.
- Comments: few, factual, plain English. No history of the change.
- Test: a program of your own in `rust-sdk/jt5295/examples/NAME/` (copy `hello`), built by `rust-sdk/jt5295/build.sh FOLDER` (with `PYTHON=$PWD/.venv/bin/python`), run in the emulator:
  `emu/target/release/vpcemu build/NAME.elf --root . --seconds N` (options in `emu/README.md`: `--key`, `--sd`, `--usb`, `--shot`, `--wav`...). Where it can, compare the register writes
  (`--wtrace`) with a C-based program's (`rust-sdk/devices/build/devices.elf`, committed). Pure logic also gets host tests.
- The emulator models what the C SDK does; if the stock-like behaviour needs the emulator changed, change it.
- The shell is zsh: run scripts as `bash <<'EOF'`. The Mac overheats: build and run only your own program, no check suites.
- **Never touch the camera or USB devices, never push.** The owner's session does that.
- Work only in your own git worktree and branch; commit there (message ending with the attribution line you were given); do not edit files you do not own (`lib.rs` has all the modules already).
  Report: what is done, what differs from the C and why, what is not done, what should be tried on the camera.
