# keymeasure: what several keys held together read

A RAM image that settles the question of [`re/keys/README.md`](../../re/keys/README.md): does each key have its own resistor (pairs can be read), or are
they a chain (the lower key hides the other)? **It ran on the camera on 2026-12-23: own resistors.** Build `15427d4da3981e4b`
(made before `MEASURED` in `apx::ladder` was updated from its results); the image in `build/` is now `88ef9d9600868fc4`, emulator only.

It asks for nothing, the six keys other than POWER, their fifteen pairs, then three triples: 25 steps, about 3.5 s each. Per step: let go of every
key, hold what the screen names, 1.5 s to settle, 1 s recorded. A reading that moved more than 24 counts is taken once more. Then the
table and a verdict (OWN RESISTORS, CHAIN or NEITHER MODEL) on the screen and in the log, and a line showing what the decoder makes of the keys held.
There, SHUTTER writes the table to the log again. POWER held 3 s ends it at any time: back to the launcher if that started it, or else the camera turns off.

It uses the screen, the keys and the USB link. The Makefile fails if a function for the flash, card, sensors, printer or speaker is in the image,
and `check.py` that the only pin level changed is PE2 (screen).

The steps for the owner are K1 in [`re/keys/README.md`](../../re/keys/README.md).

    make && ./run_emu_checks.sh      # needs emu built; about 40 s; by hand only, GitHub no longer runs it

`run_emu_checks.sh own chain last poweroff` plays the owner on each of the emulator's **invented** ladders (`--ladder own`, `chain`, `last`) with 3 counts of noise. On 2026-12-23
each gave the right verdict and table, the live line was right on the first two, and POWER turned the camera off.
