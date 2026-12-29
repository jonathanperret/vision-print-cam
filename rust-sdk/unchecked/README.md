# unchecked: what the reference has from other cameras only

A test program for the camera. It measured here what [the hardware reference](../../docs/hardware/README.md#how-far-to-trust-it) had from other cameras only: found by [matu6968](https://github.com/matu6968/appotech-sdk) on
two other cameras with this chip. All of it has run on the camera and what it found is in the
reference.

At the start, before USB and the screen, it measures the rates of sound at 96 MHz (15 s, black screen, silent). Then UP and DOWN choose a test, SHUTTER runs it, and the results go to the log.
POWER held 2 s leaves. Nothing is written to the flash or the card; the only pin driven is PA7, the
blue LED; the pins of banks A and B with no known use are read as inputs, with their pulls.

| Test | Question | How to read it |
|---|---|---|
| speaker rates, microphone rates (and at the start, at 96 MHz) | do the codes give the table's rates, and two thirds of them at 96 MHz? | samples a second beside the ones expected |
| watchdog: what it reads | the register after each write | written, read |
| watchdog: time 3 to 7 | how long until the reset? | **the camera restarts**: launch the program again, its first line says how long it took |
| JPEG: plain, larger | is the file 4:2:0? are lines a multiple of 32 bytes apart when enlarging? | fetch the files; upright lines lean if the lines are taken 304 apart |
| JPEG: smaller | can the encoder reduce? | an error, or a file to look at |
| PA7 forced | do the force registers win over the level? | pins that float, as inputs: the log. PA7 as an output, the LED: 5 slow blinks if force high works, 2 s dark, 10 fast blinks if force low works |
| sensor controls | gain, contrast, brightness, white balance | brightness, spread, V and U of a scene that must not change |
| sensor timing | does writing a timing register stop the pictures? do more lines slow them? | pictures in 2 s |
| USB memory, endpoints | do endpoints 5 and 6 have registers? what is above `0x8fff`? how long does a packet take to copy? | the log; needs the cable |

The scaler's bit of the screen is a window of page 5 of [compositor](../compositor/README.md), "no bit 7".

```sh
cargo vpc build unchecked && cargo vpc launch rust-sdk/unchecked/build/unchecked.elf
.venv/bin/python tools/camtest.py rust-sdk/unchecked/all.cam      # all but the watchdog's times, some two minutes
cargo vpc apxd read ADDRESS LENGTH FILE.jpg                       # a file, by the log's address and length
```
