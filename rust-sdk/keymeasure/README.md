# keymeasure: what several keys held together read

A RAM image that measures whether each key has its own resistor (pairs can be read) or they are a chain (the lower key hides the other).
On this camera each has its own: [`re/keys/README.md`](../../re/keys/README.md).

It asks for nothing, the six keys other than POWER, their fifteen pairs, then three triples: 25 steps, about 3.5 s each. Per step: let go of every
key, hold what the screen names, 1.5 s to settle, 1 s recorded. A reading that moved more than 24 counts is taken once more. Then the
table and a verdict (OWN RESISTORS, CHAIN or NEITHER MODEL) on the screen and in the log, and a line showing what the decoder makes of the keys held.
There, SHUTTER writes the table to the log again. POWER held 2 s ends it at any time: back to the launcher if that started it, or else the camera turns off.

It uses the screen, the keys and the USB link. `check.py` checks that the only pin level changed is PE2 (screen).

The steps for the owner are K1 in [`re/keys/README.md`](../../re/keys/README.md).

    cargo build && ./run_emu_checks.sh      # needs emu built; about 40 s; by hand only

`run_emu_checks.sh own chain last poweroff` plays the owner on each of the emulator's **invented** ladders (`--ladder own`, `chain`, `last`) with 3 counts of noise.

What was tried and measured, with dates and builds: [history](../../docs/history/keymeasure.md).
