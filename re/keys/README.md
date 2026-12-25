# Several keys at once on the ladder

**Measured on the camera on 2026-12-23** (test K1, [`rust-sdk/keymeasure`](../../rust-sdk/keymeasure) build `15427d4da3981e4b`, log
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
- Going and steering are not: beside UP, BACK reads 115..118, M 123..126 and PRINT 125..128, UP alone 130..133. The game reads them from fixed bands
  (`rust-sdk/drive/core/src/beside.rs`), not with the decoder: BACK and M are read, PRINT is not, its margin being the smallest. M turns right well on the camera (owner, 2026-12-24).
- DOWN beside UP (127..130) is not told: pressing both goes.
- UP + SHUTTER with BACK or M, computed as 87 and 91 beside 94 for the two alone, is told apart by DOOM (`apx::together`, until 2026-12-25 C code in its
  fork: bursts of four readings, two bursts that agree); it works on the camera (owner, 2026-12-24). So does DOWN added to SHUTTER.
- Leave POWER out: it hides everything, and held it turns the camera off.

## Another camera

Its resistors differ a little, and beside UP a few counts decide. `rust-sdk/keycal` measures the camera at hand and leaves `/KEYS.CFG` on its card;
the driving games read it (`apx::multikeys::calibration`) and place their bands around its values. The values above are the first camera's (2026-12-23). The second (2026-12-25): UP 133, UP with M 126, UP with BACK 118, the others within 2 counts.

## The decoder

`apx::ladder` (integers, no hardware) and `apx::multikeys` (readings from the camera), in [`rust-sdk/apx`](../../rust-sdk/apx/src/ladder.rs):

```rust
use apx::{ladder::{Calibration, Decoder, KeySet, Rules, Wiring}, multikeys::MultiKeys};

let drive = KeySet::DOWN.with(KeySet::BACK).with(KeySet::PRINT).with(KeySet::UP);
let mut keys = MultiKeys::new(Decoder::new(Calibration::this_camera(Wiring::OwnResistors), drive, 2, Rules::DEFAULT));
// every frame, as often as possible:
keys.poll(&board.keys);
if keys.keys().has(KeySet::DOWN) { /* accelerate */ }
```

It lists the states the program can meet and takes the nearest once three readings (about 18 ms) agree. When two states are close it prefers the one that
changes fewest keys. `sure()` gives only the keys held in every state that fits. `apx::Keys` and its events are unchanged.

[`rust-sdk/ladder-test`](../../rust-sdk/ladder-test) (`cargo test --release`) plays random presses to it on a simulated ladder with bouncing contacts and
noise. With the driving keys, 60,000 states: none wrong with resistors as measured or 1 % off, one wrong at 5 % off, none at 5 % once calibrated with
`with_measured`. With DOWN, BACK, M, PRINT up to two at once: at most 0.01 % wrong. Sets that rely on UP plus another key: 4 to 6 % wrong. These are
results on the model. On the camera, keymeasure's last page (DOWN, BACK, M, PRINT and SHUTTER, up to two at once) named DOWN with BACK, M, PRINT and
SHUTTER, and SHUTTER with BACK, M and PRINT (log of K1). It does not ask for UP, so UP shows its value there and no name.

## Test K1: how it was done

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
