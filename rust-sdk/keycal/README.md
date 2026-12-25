# keycal: calibrates the keys

The seven keys share one analogue value ([`re/keys/README.md`](../../re/keys/README.md)). The driving games go with UP and steer with BACK and M, and beside UP
these change the value by 15 and 7 counts out of 1023: on a second camera, whose resistors differ a little, the values measured on the first do not fit.
In the emulator, a camera on which UP alone reads 128.5 instead of 131.4 loses M beside UP, or takes it for BACK (`check.py`).

It asks for the six keys other than POWER, then UP with M, with BACK, with PRINT and with DOWN: ten steps of about three seconds, with arrows towards where the keys
are. A pair not held properly within 30 seconds is computed from the single keys, and the last page says so. UP with PRINT
is 2 counts from UP with M: it is kept only if the sums of four readings, which the games look at, stay a count apart (else the last page says so), and the games look for PRINT beside UP only
then. The same goes for UP with DOWN, 2 counts below UP alone. It then writes `/KEYS.CFG` on the card, a
line `KEY=counts` for each, and shows a page to try the keys, whose arrows fill for
those found (`apx::decoder`, the detection all programs use). What the keys read is always under the bar, on every page. To do it
again, start it again. POWER held 3 s leaves at any time; before the last step nothing is written.

`apx::multikeys::calibration()` (feature `card`) reads the file; without it, or if it makes no sense, a program uses the first camera's values. **Sunday
Drive, Windup Post, La Grande Pagaille** and **DOOM** read it when they start (DOOM when it mounts the card, in `platform_card_mount`). Programs that read
one key at a time do not need it: they allow 29 counts.

The file belongs to the camera but is on the card: a card moved to another camera brings the wrong calibration along.

    cargo build && ./run_emu_checks.sh      # needs emu, drive and DOOM built; about 40 s; by hand only

**Ran on the camera** (the second 211646, 2026-12-25, build `0974da9969c6847f`), all eight steps measured, about 145 readings each, which hardly move: UP 133, DOWN 915,
BACK 512, M 705, PRINT 787, SHUTTER 254, UP with M 126, UP with BACK 118. The fixed band the games had then took a new M beside UP up to 125.0 only, and
kept one already found up to 126: right was missed when M came after UP. With the calibration Sunday Drive turned right every time (owner, the same day; the
game's own detection, since replaced by the library's). A later run the same day: UP with PRINT 127.8 (127 to 129), and every pair named on the last page (owner) but UP with DOWN,
which was not looked for yet; saving takes 25 ms.
