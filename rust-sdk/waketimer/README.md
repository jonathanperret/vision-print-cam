# waketimer: does the clock's alarm turn the camera on?

A test program, **never run on the camera**. The sequence it sends is in the header of [src/lib.rs](src/lib.rs); it comes from the
stock firmware, which carries an alarm function (`0x02036228`) but only ever calls it to switch the alarm off.

Keys: M: alarm in 20 s, camera left on (shows whether the pending bit comes up). SHUTTER: alarm in 60 s, then power off (only with no
computer connected). DOWN: alarm off. POWER: alarm off and power off.

It writes bytes 4..8 of the chip's memory, the alarm's time, and bits `0x21` of chip register `0x58`. It never writes the clock's
count or the flash. In the emulator it was run through both paths; the emulator has no alarm, so whether one fires is untested.

    make          build/waketimer.elf
