# waketimer: does the clock's alarm turn the camera on?

A test program, **never run on the camera**. The sequence it sends is in the header of [src/lib.rs](src/lib.rs); it comes from the
stock firmware, which carries an alarm function (`0x02036228`) but only ever calls it to switch the alarm off.

Keys: M: alarm in 20 s, camera left on (shows whether the pending bit comes up). SHUTTER: alarm in 60 s, then power off (only with no
computer connected). DOWN: alarm off. POWER: alarm off and power off.

It writes bytes 4..8 of the chip's memory, the alarm's time, and bits `0x21` of chip register `0x58`. It never writes the clock's
count or the flash. In the emulator it was run through both paths; the emulator has no alarm, so whether one fires is untested.

    make          build/waketimer.elf

## Ran on the camera (2026-12-24): the alarm turns the camera on

- With the camera on and the cable in, the pending flag came at the alarm's second (`PENDING at alarm+0 s`, read by the owner).
- Alarm set 60 s ahead, cable out, power-off: the camera turned itself on, seen by the owner, who had not touched it. The delay was not
  timed. It came up in the stock firmware, which switches the alarm off.
- Read there: chip memory 8..15 `aa 6a 2e a3 8a 5c 80 0b` (`aa` at 8: by the stock code's reading, the 32 kHz crystal); registers
  40/42/44/54/58 = 16/50/00/21/0c; `88e0` = 00220241; status `0x18` = 8080.
- The first build froze at its first screen; reading the status from `0x18` in place of `0x11` was the only change to the one that ran.
- Started from the stock firmware with the start-up cleaning of `tools/bootmarks.py clean`, as this branch's SDK does not have it yet.
- Not known: which of the two bits `0x21` of register 58 matters; whether a program of ours in the flash could tell this wake from the POWER
  key (the marker byte `A` is what stock looks at).
