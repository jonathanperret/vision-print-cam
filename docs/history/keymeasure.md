# keymeasure: history

Moved here from [its README](../../rust-sdk/keymeasure/README.md) on 2026-12-26, as it was written. Not instructions.

A RAM image that settles the question of [`re/keys/README.md`](../../re/keys/README.md): does each key have its own resistor (pairs can be read), or are
they a chain (the lower key hides the other)? **It ran on the camera on 2026-12-23: own resistors.** Build `15427d4da3981e4b`
(made before `MEASURED` in `apx::ladder` was updated from its results); the image in `build/` is now `88ef9d9600868fc4`, emulator only.

`run_emu_checks.sh`, on 2026-12-23: each of the emulator's ladders gave the right verdict and table, the live line was right on the first two, and POWER turned the camera off.
