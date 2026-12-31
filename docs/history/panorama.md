# Panorama: what was compared and measured

The program: [rust-sdk/panorama](../../rust-sdk/panorama/README.md).

**Compared with the C** (2026-12-31). The firmware headers of commit `50d67b6`, whole, compiled on
the computer with the camera's side stubbed out, and `panorama-core`, given the same pictures: an
invented scene of the original's tests and three photographs, four directions, three sweeps of 3 to
20 shots each, with drifts, changes of brightness, refused joins and undos. The same, byte for
byte: 2019 registrations and guides, 805 joins (1202 whole panoramas read back), 384 masks and
their counts of ink, 1,337,076 printed lines, 432 x 3 heat checks. The same RGB565 at every pixel,
after the turn for the panel: 2067 live screens, 1971 previews, 48 "tracing" screens, 23,767
alerts, in both languages. The same offers for 30,000 invented ends of a print. The heat check is
`pst_buffer_figures` of printer-cam-lib's patched driver. Not compared: the screen for a sensor
that does not work, and the order of things in `src/main.rs`, which was read, not run, against
`app.h`.

**In the emulator** (2026-12-31, builds `758798b67e19970a` and `0f746480c087ec8a`, which differ by
the closing picture only). Prints of 462, 1122 and 6336 lines, whole, 80 lines of feed after each,
the last with the head's supply on for 114.7 s, without an objection of the head model. Paper out
after 131 lines: the alert, a new roll offered. Too hot after 132: the alert, and PRINT after the
rest did the 330 lines left. The emulator does not warm the head.

| | Emulated |
|---|---|
| Live view, searching or aligned | 6 to 8 frames per second; 57 to 65 ms for the registration, 27 ms for the screen |
| Live view, before the first shot | 14 frames per second |
| Preview from PRINT, 3 shots | 0.77 s |
| Preview after the 20th shot (3778 x 229) | 3.9 s, the six masks of smoothing 11 together |
| The longest step of the masks between two looks at the keys | 34 ms |
| A line of the print | 91 us at most |

The original's figures, of its own emulated runs on other scenes (its `DEVLOG.md`): 1.09 s from
PRINT to the first style for 3 shots, 3.64 s from the 20th to its first preview, with three masks.
No frame rate.

**On the camera** (2026-12-31, build `758798b67e19970a`, from RAM). A PHOTO strip printed by the
owner, whole: 1742 lines and 80 of feed, the head's supply on for 29.0 s, longest pulse 120 units,
thermistor 798 at the start, 546 at the lowest and 551 at the end, 122 us at most to make a line.
The owner found the joins okay and the letters' colours good. Not tried there: a sweep of many
shots.
