# Printer Cam Face Remix: history

What was checked and measured for [the port](../../rust-sdk/face-remix/README.md). Not instructions.

2026-12-31, from Julien Dorra's commits `ee97a3a` (program) and `e409781` (library). Emulator and
Mac only: this version has not run on the camera yet.

## `core/` against the original C

Both compiled for the Mac and run on the same inputs, the Rust with overflow checks; the comparison
program is not kept here. No difference but the one intended, `1 S` for the POWER key on the screen
of a sensor that fails.

- 820 still pictures (700 made from the two portraits, 120 synthetic): the eyes, found in 348; 2095
  alignments.
- 2000 live pictures followed one after the other, with their screens; 706 ready for the photo.
- The photo at half size; 72 printed squares with their heat, whole and resumed; the reviews and
  countdowns in both languages.
- 6930 ends of a print: what is offered, whether the counts are right, and the alerts. The notices
  and printing screens, 3000 random labels, 2000 ovals.

Screens were compared as colour numbers and as the NV21 bytes sent to the display.

## In the emulator

Build `196d7283c1128b86`:

- The whole strip: three jobs of 384 lines and 24,576 pulses, feeds of 8, 8 and 80, 1248 dot rows,
  8.8, 8.8 and 9.8 s of supply, longest pulse 120 units.
- Head hot after 137 lines of part 2: alert E9, PRINT, then the 247 lines left and the feed. The
  heater masks of the whole strip, in order, are the same as those of the strip that did not stop.
- Pictures at a half and at a third of their brightness: 77% and 84% of dot-passes heated, refused
  as too dark before anything heats. At a fifth, the eyes of the second portrait were not found.

Build `cff3a42dbd2576e8`, the same code but for its comments: no paper at the start, paper out in a
part and in the last feed, BACK during a rest, the kinds of mix, the larger variation, both
languages, the selfie again, the minute without a key, no face, no sensor, POWER.

The original's `check_strip.py` stopped at its limit of 200 us for a pulse: 200.494 us here. Its
later checks did not run.

Times: a live picture 123 ms while a face is followed (73 of them for the eyes), 91 ms without a
face; the eyes in a photo and the alignment 0.29 to 0.36 s; the three prints 1.85 s. The original's
own times were not measured. Before the trees' coordinates were worked out once a size, a live
picture took 164 ms.

## The models

`facefinder` is byte for byte `core/facefinder` of nenadmarkus/pico (blob `ce527413`), and not the
file of that name in Pigo. `pupils.bin` was made again from Pigo v1.4.5's `cascade/puploc` with the
steps of the original's `web/models.py`: the same bytes. That `puploc` is byte for byte the
`puploc.bin` that Nenad Markuš's picojs examples download, so the pupils' trees are theirs,
passed on by Pigo.
