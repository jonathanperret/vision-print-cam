# Several keys at once on the ladder

**Measured on the camera on 2026-12-23** (test K1, the program `rust-sdk/keymeasure`, no longer here: `git checkout 65aa6872 -- rust-sdk/keymeasure`; build `15427d4da3981e4b`, log
`logs/keymeasure-20261223-111019.log`, not in Git): **each key has its own resistor**, so two keys can be read at once.

The seven keys share one voltage (ADC channel 3). A key joins the line to ground through its own resistor; with several held, the conductances add:
`v = 1023 / (1 + sum(1023 / v_i - 1))`. All 15 pairs and the 3 triples tried read within 1.5 counts of that (mean error 0.8; the other candidate, a
chain in which the lower key hides the other, was off by 66.6). Common values fit within 3 counts: 1.5, 3.3, 10, 22, 33 and 82 k with a
9.93 k pull-up (a fit, `python3 ladder.py` has the method; nobody has read the parts).

## Measured values

Mean of about 153 readings over one second, and their range. A held key's readings span 3 to 7 counts.

| Key | Mean | Range | | Key | Mean | Range |
|---|---|---|---|---|---|---|
| none | 1022.8 | 1022..1023 | | M | 705.0 | 703..708 |
| UP | 131.4 | 130..133 | | PRINT | 787.0 | 785..792 |
| SHUTTER | 254.3 | 251..258 | | DOWN | 913.8 | 911..916 |
| BACK | 513.8 | 511..516 | | POWER | 6 (2026-12-20) | not part of K1 |

Two keys, mean (range):

| | SHUTTER | BACK | M | PRINT | DOWN |
|---|---|---|---|---|---|
| **UP** | 94.1 (93..96) | 116.3 (115..118) | 124.2 (123..126) | 126.5 (125..128) | 129.4 (127..130) |
| **SHUTTER** | | 203.1 (199..204) | 227.6 (226..232) | 235.8 (234..240) | 247.2 (245..249) |
| **BACK** | | | 418.2 (415..421) | 445.9 (443..449) | 483.6 (481..486) |
| **M** | | | | 583.5 (581..586) | 650.8 (647..653) |
| **PRINT** | | | | | 719.6 (717..723) |

BACK+M+PRINT 371.8, BACK+M+DOWN 398.4, BACK+PRINT+DOWN 423.4.

- SHUTTER read 240 on 2026-12-20 and 254 now (the stock table's centre is 255). Why is not known.
- **POWER hides every other key**: 5.8 to 6.0 computed with any of them, and the owner saw 6 stay 6 whatever else was pressed.
- The one-key table of the stock firmware and the SDK (tolerance 29) would take PRINT+DOWN for M, and BACK+DOWN for BACK.
- `ladder.py` still uses the single values of 2026-12-20. The emulator uses the ones above, and own resistors by default.

## What can be told apart

From the measured ranges:

| Keys | Told apart? |
|---|---|
| DOWN, BACK, M, PRINT, up to two at once | yes, every range is 9 counts or more from the next |
| the same four, up to three at once | BACK+M (415..421) touches BACK+PRINT+DOWN (421..426); the others are clear (M+PRINT+DOWN and all four not measured) |
| SHUTTER with BACK | yes |
| SHUTTER with M, PRINT or DOWN | ranges are separate by 2 to 5 counts: little margin |
| UP with SHUTTER or BACK | yes, by 19 and 5 counts |
| UP with M, PRINT or DOWN | UP is seen; the ranges of the other key overlap or touch |
| POWER with anything | no |

## Controls for a driving game

UP, DOWN and POWER are left of the screen, BACK, M and PRINT right of it, SHUTTER on top.

Sunday Drive ([`rust-sdk/drive`](../../rust-sdk/drive)) goes with UP, brakes with DOWN and steers with BACK and M (PRINT until 2026-12-24), as the owner asked
(2026-12-23: DOWN to go was unexpected).

- Braking and steering are clear of each other and of either key alone (measured).
- Going and steering are 7 counts apart at best: beside UP, BACK reads 115..118, M 123..126 and PRINT 125..128, UP alone 130..133, DOWN with UP 127..130. BACK and M are told
  on every camera, PRINT and DOWN only on one whose calibration has them (below).
- UP + SHUTTER with BACK or M, computed as 87 and 91 beside 94 for the two alone, is told apart; it works on the camera (DOOM, owner, 2026-12-24).
- SHUTTER with PRINT reads 236, 6 counts from its nearest neighbour; told since 2026-12-25.
- UP with two of BACK, M, PRINT and DOWN, computed for the second camera: M and DOWN 123.8, M and PRINT 121.2, BACK and DOWN 116.1, BACK and PRINT 113.8, BACK and M 111.9; the nearest
  other combination is 1.8 counts away. Told apart since 2026-12-25, only with a calibration that has both PRINT and DOWN beside UP; before, M and PRINT were taken for BACK (log of the camera).
  Tested with the camera up to 0.4 counts off what is computed (`rust-sdk/ladder-test`, `two_beside_up`). The five values are not measured, but all five combinations worked on that camera, in DOOM (owner, 2026-12-25). PRINT and DOWN together read what M does,
  and are not told.
- Leave POWER out: it hides everything, and held it turns the camera off.

## Another camera

Its resistors differ a little, and beside UP a few counts decide. "Calibrate keys" in the camera application's settings measures the camera at hand and leaves `/KEYS.CFG` on its card;
the games read it (`apx::multikeys::calibration`), and the decoder places its limits around its values. The values above are the first camera's (2026-12-23). The second (2026-12-25): UP 133, UP with M 126, UP with BACK 118, UP with PRINT 127.8 (127 to 129), the others within 2 counts; about 145 readings each, which hardly move.
UP with PRINT is 2 counts from UP with M, and UP with DOWN 2 below UP alone: each is kept only if the sums of four readings, which the decoder looks at, stay a count apart. The file belongs
to the camera but is on the card: a card moved to another camera brings the wrong calibration along. Programs that read one key at a time do not need it: they allow 29 counts.

## The decoder

Which keys are down is decided in one place for every program (owner, 2026-12-25): [`apx::decoder`](../../rust-sdk/apx/src/decoder.rs), arithmetic only. Programs use `HeldKeys`
(`apx::multikeys`), which takes the readings:

```rust
use apx::{ladder::KeySet, multikeys::{self, HeldKeys}};

let mut keys = HeldKeys::new(&multikeys::calibration());
// every picture:
if keys.read().has(KeySet::UP) { /* accelerate */ }
```

A program that draws for long gives `HeldKeys::reading` what a `multikeys::Reader` finds meanwhile, some microseconds each time (Sunday Drive).

A burst of four readings every 10 ms, and at once when a reading differs from the last burst by more than 3 counts; two bursts have to agree, half a
millisecond apart for a change. Polled: no timer, no interrupt; each conversion is started by the program. `read` waits for its conversions, 25 us each on the camera, 14 of them the
driver's settling time (measured 2026-12-25; the ladder needs less: right after 5 looks at the register instead of 200, following channel 9). With the channel kept selected (`Reader`)
a conversion takes 11.5 us and nothing waits. A value within 0.6 counts of a limit has to hold for four decisions. Without UP the nearest combination is taken, with a preference for
the one that changes fewer keys. `apx::Keys` and its events are unchanged.

**How long a contact takes to settle** (second camera, 2026-12-25; 54 presses and 54 releases by the owner, one reading every 61 us, [settling.csv](settling.csv)): 0.3 ms at most, mostly less than one reading, then
nothing in 27 ms. On the way a single reading may be any value, another key's included: 511 as SHUTTER was let go, which is BACK. So one reading is never believed.

Until 2026-12-25 Sunday Drive, Windup Post and La Grande Pagaille had a detection of their own beside UP, and a nearest-value decoder for the rest. In Sunday Drive in the emulator, a
second key beside UP was found after 34 to 37 ms then, 5 to 8 now (medians of 12 presses).

[`rust-sdk/ladder-test`](../../rust-sdk/ladder-test) (`cargo vpc test rust-sdk/ladder-test`) plays every combination told, on cameras with keys up to 1.5 % off: at most 19 of 50,000 states wrong
once calibrated, up to 2,762 with the first camera's values. These are results on the model, whose noise is an assumption.

## Test K1: how it was done

(With the program as it was, above.)

Steps for K1 (RAM only; it uses the screen, the keys and the USB link, not the printer, sensors, card or flash). About 2 minutes:

1. Camera on with the card, plugged in, the card unmounted (`diskutil unmountDisk`), the broker running.
   `.venv/bin/python tools/ramlaunch.py rust-sdk/keymeasure/build/keys.elf`.
2. Do what the screen asks, 25 times: let go of every key, then hold the keys it names until it says to let go. Press firmly. A step asked for a second time
   means the reading moved. The three-key steps come last. **Never press POWER along with other keys**; it is not asked for.
3. At the end, read the big line at the top: OWN RESISTORS, CHAIN or NEITHER MODEL. A photo of the screen is useful.
4. Hold DOWN, then add BACK, then PRINT instead of BACK: does the yellow line at the bottom name the keys held?
5. Press SHUTTER once (it writes the table to the log again), then `.venv/bin/python tools/apxd.py logs`, and keep it in `logs/`.
6. POWER held 3 s, then let go: off.

**K1 result** (2026-12-23, launched at 11:06): **OWN RESISTORS**, mean error 0.8 counts against 66.6 for a chain, widest reading 7 counts. All 25 steps
done by the owner, no step needed a second try in the part of the log kept (its first lines were lost). Values in "Measured values" above, and in
`MEASURED` in `rust-sdk/apx/src/ladder.rs`. The owner noticed that the last page does not name UP: it is not among the keys that page asks the decoder for. POWER
was not part of the test; the owner saw it read 6 whatever else was pressed.
