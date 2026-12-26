# Dimming the backlight

A program loaded into RAM read register `0x54` of the PMIC once, then wrote it with bit 6 set and cleared in turn, timed by the 32768 Hz counter. Keys chose the share of the time on (100 to 2 %) and the rate (1 to 2000 Hz).

- 1000 writes in a row all succeeded, 8 µs each. Read back after a write, the register held what was written (21 switches, none wrong).
- The longest gap between two passes of the loop before a switch was under 0.1 ms, so the shares asked for were the shares given.
- By eye: blinking at 1 Hz; at 50 Hz dimming and steady; at 100, 200 Hz and above no effect. No whine.
- A phone's film of the screen (30 frames a second, exposure left automatic) had dark or partly dark frames at 50 Hz with 15 % on or less (off for 17 ms or more), none with 25 % or more (off for 15 ms or less), and none at 100 Hz, 2 % (off for 9.8 ms). Its exposure changed all the time, so it says nothing of how much dimmer the screen was.

The delay of 10 to 15 ms is inferred from these: nothing measured it. What holds the light up (the PMIC, the LED's supply, a capacitor) is not known.
