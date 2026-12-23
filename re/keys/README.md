# Several keys at once on the ladder

Written on 2026-12-23, on a computer. **Nobody has read this camera's ladder with two keys down.** Every value for a combination below is a
prediction. The test that settles it is K1 in [`CAMERA-TESTS.md`](../../CAMERA-TESTS.md) ([`rust-sdk/keymeasure`](../../rust-sdk/keymeasure)).
`python3 ladder.py` prints the fits and predictions.

The seven keys share one voltage (ADC channel 3). Measured, one key at a time (AGENTS.md, "Buttons"): POWER 6, UP 131, SHUTTER 240, BACK 514,
M 705, PRINT 788, DOWN 916, none 1023.

## How is it wired?

| Wiring | Two keys read | Evidence |
|---|---|---|
| **Own resistors**: each key joins the line to ground through its own resistor | lower than either key; the conductances add | **likely, not proven** |
| **Chain**: the keys tap one string of resistors | what the lower key reads alone; the other is hidden | not ruled out |

- Single readings cannot decide: either wiring can give any set of seven values. What can be asked is which one needs only standard resistors.
- This camera (6 keys; pull-up left free between 9.6 and 10.4 k): both fit E24 values about equally well, 2.2 counts rms. Own resistors: 1.5, 3, 10,
  22, 33, 82 k. That is the less likely of the two to be luck: 2 of 60 random ladders fit as well, against 39 of 60 for the chain.
- The Silvergear, a sister camera, 4 keys measured by the reference project's author: own resistors of 1.5, 6.8, 10 and 15 k with a 10 k pull-up fit within
  1.1 counts, all common E12 values; none of 100 random ladders fits as well. Its chain fit was not ruled out separately.

## Predictions with own resistors

`v = 1023 / (1 + sum(1023 / v_i - 1))` over the keys held.

| | SHUTTER | BACK | M | PRINT | DOWN |
|---|---|---|---|---|---|
| **UP** | 92 | 116 | 124 | 126 | 129 |
| **SHUTTER** | | 195 | 217 | 224 | 234 |
| **BACK** | | | 419 | 447 | 486 |
| **M** | | | | 585 | 653 |
| **PRINT** | | | | | 723 |

BACK+M+PRINT 373, BACK+M+DOWN 400, BACK+PRINT+DOWN 425, M+PRINT+DOWN 548. **POWER hides everything** (5.8 to 6.0 with any key).
The one-key table of the stock firmware and the SDK (tolerance 29) would take PRINT+DOWN for M, and BACK+DOWN for BACK.

## What can be told apart

The noise is an **assumption**, plus or minus 3 counts: the raw log of the key measurement is not in Git.

| Keys a program uses | Own resistors | Chain |
|---|---|---|
| DOWN, BACK, PRINT, up to two at once | yes, 28 counts apart or more | only the lower key |
| DOWN, BACK, M, PRINT, up to two at once | yes, 18 counts (M against PRINT+DOWN) | only the lower key |
| the same four, up to three at once | mostly, 6 counts | only the lower key |
| UP with anything | UP is seen, the other key is not (2 to 8 counts) | UP only |
| SHUTTER with BACK | yes, 22 counts | SHUTTER only |
| SHUTTER with M, PRINT or DOWN | SHUTTER is seen; which other is doubtful (6 to 7 counts) | SHUTTER only |
| POWER with anything | no | no |

## Controls for a driving game

UP, DOWN and POWER are left of the screen, BACK, M and PRINT right of it, SHUTTER on top.

| Action | Key | Thumb |
|---|---|---|
| Accelerate | DOWN | left |
| Steer | BACK and PRINT | right |
| Brake | UP | left |

- Accelerating and steering read 28 counts from any other state of these keys.
- UP is always seen, so the brake always works. What is steered meanwhile is not known: the game should keep the last direction, or let it straighten.
- It is also the best choice if the ladder is a chain: steering then hides DOWN, and the decoder goes on assuming DOWN is held until the steering key
  is let go. `sure()` leaves DOWN out then. Accelerating automatically would be the safer design in that case.
- Leave POWER out: it hides everything, and held it turns the camera off.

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
results on the model, not on the camera.
