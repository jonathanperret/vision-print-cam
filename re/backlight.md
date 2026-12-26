# Dimming the backlight

A program loaded into RAM read register `0x54` of the PMIC once, then wrote it with bit 6 set and cleared in turn, timed by the 32768 Hz counter. Keys chose the share of the time on (100 to 2 %) and the rate (1 to 2000 Hz).

- 1000 writes in a row all succeeded, 8 µs each. Read back after a write, the register held what was written (21 switches, none wrong).
- The longest gap between two passes of the loop before a switch was under 0.1 ms, so the shares asked for were the shares given.
- By eye: blinking at 1 Hz; at 50 Hz dimming and steady; at 100, 200 Hz and above no effect. No whine.
- A phone's film of the screen (30 frames a second, exposure left automatic) had dark or partly dark frames at 50 Hz with 15 % on or less (off for 17 ms or more), none with 25 % or more (off for 15 ms or less), and none at 100 Hz, 2 % (off for 9.8 ms). Its exposure changed all the time, so it says nothing of how much dimmer the screen was.

## The share of time lit at 50 Hz

The program then ran the shares by itself, 3 s each, on a white screen, filmed by a phone in slow motion (120 pictures a second). Each picture's brightness in the middle of the screen, made linear and divided by that of the lit pictures around it, gives the part of its exposure that was lit; the mean over a step is the share of time lit, whatever the exposure did.

| Bit set | 100 % | 75 % | 50 % | 35 % | 25 % | 15 % | 10 % | 5 % | 2 % |
|---|---|---|---|---|---|---|---|---|---|
| Lit | 99 % | 100 % | 97 % | 83 % | 71 % | 62 % | 61 % | 57 % | 54 % |

From 50 % down, the time lit beyond the time set is 9.3 to 10.4 ms. The steady steps, which should give 100 %, gave 95 to 99 %: take a few percent as the error.

 So the light stays up for about 10 ms after the bit is cleared (less any delay in coming on, which was not told apart). What holds the light up (the PMIC, the LED's supply, a capacitor) is not known.
