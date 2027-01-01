# Printer Cam Face Remix: history

What was checked and measured for [the port](../../rust-sdk/face-remix/README.md). Not instructions.

2026-12-31, from Julien Dorra's commits `ee97a3a` (program) and `e409781` (library).

## On the camera

Build `196d7283c1128b86`, 2026-12-31, from RAM. The owner took both portraits (eyes found in 371 and
373 ms) and printed a strip: the three portraits came out whole. Whether the second and the third
are darker could not be told, as the pictures differ. The strip was torn during the first rest of
five seconds, which cut through the first portrait: the paper has then moved only 8 lines past it,
while the tear bar is reached after 80. The colours of the letters were wrong (owner): NV21, below.

## Colour numbers to the screen

The first build sent its screens as NV21, as the original does: one colour for 2 x 2 pixels, while
the letters' strokes are 2 pixels wide. Since build `125723a3504074ad` they are colour numbers, a
byte a pixel (64 greys and 3 inks), looked up by the screen's hardware. That build has not run on
the camera yet.

- Against the C, on the Mac: 18,522 screens, all those listed below but the sensor's, the labels and
  the ovals. The 16-bit colour of each pixel is the one the C has before its NV21 step, and no byte
  is 255.
- In the emulator, its caches holding their contents: 15 screens (live pictures, reviews, printing,
  countdown, alerts, no sensor, and the review after POWER was let go), each pixel the same as the
  program's own drawing.
- POWER's closing eye, in the live picture, the review and an alert: it closes, opens again when
  POWER is let go, and the program ends. `apx::hold` draws it on NV21 planes only, so the screens go
  as NV21 while it shows.
- Time of a live picture in the emulator, before and after: 123 and 106 ms with a face, 91 and 74 ms
  without. Pictures in 9 s: 64 and 75, 88 and 107.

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

Times of these builds: a live picture 123 ms while a face is followed (73 of them for the eyes), 91
ms without a face; the eyes in a photo and the alignment 0.29 to 0.36 s; the three prints 1.85 s.
The original's own times were not measured. Before the trees' coordinates were worked out once a
size, a live picture took 164 ms.

## The models

`facefinder` is byte for byte `core/facefinder` of nenadmarkus/pico (blob `ce527413`), and not the
file of that name in Pigo. `pupils.bin` was made again from Pigo v1.4.5's `cascade/puploc` with the
steps of the original's `web/models.py`: the same bytes. That `puploc` is byte for byte the
`puploc.bin` that Nenad Markuš's picojs examples download, so the pupils' trees are theirs,
passed on by Pigo.

**The letters, with the screens as colour numbers** (2026-12-31): seen on the camera by the owner,
"look great". The build put on the card for it: `f2a888b2373ba587`.

## Without the rests (2027-01-01)

Julien Dorra's commit `99a223d` (library `1f10e1b`): no more five seconds with the printer off
between two portraits, and BACK no longer gives up the ones left. The port follows; the screen that
counted the seconds is gone. His screens also go as colour numbers now, as ours did already; his
limit of a pulse, one unit shorter (119), is in his printer driver and was not taken over.

In the emulator, build `8c644274ead2fdc9`, its caches holding their contents: the three parts whole,
1248 dot rows, 42 ms with the supply off between two parts, 8.8, 8.8 and 9.8 s of supply, longest
pulse 120 units. Part 1 stopped by a hot head after 111 lines and finished with PRINT: the two
others follow, and BACK pressed in the second changes nothing. Not run on the camera yet.
