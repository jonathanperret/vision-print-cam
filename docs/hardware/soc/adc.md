# ADC

One converter of 10 bits, 0 to 1023, for all channels. Works on the camera (M) as in [adc.rs](../../../rust-sdk/jt5295/src/adc.rs); stock `0x0202c11c`–`0x0202c1e0`, `0x02032c74` (F).

| Register | Meaning |
|---|---|
| `0x9170` | 3:0 channel; 4 on; 6 busy (read); 7 start: a conversion begins when it goes from 0 to 1 |
| `0x9174` | divider, 7 bits: 144 MHz / (2 f) − 1. 71 for 1 MHz. Reads 0 |
| `0x9178` | result, 9:0 |
| `0x8840` bit 29 | clock gate, 0 to use it |
| `0x8868` bit 15 | the reference that channel 11 measures. Without it channel 11 reads about 620 in place of 246 (M) |

| Channel | On this camera |
|---|---|
| 1 | PA6, thermistor of the print head |
| 3 | the seven keys |
| 9 | battery, through a divider of 2 that bit 5 of power chip register `54` connects |
| 11 | internal reference |
| others | not looked at |

**One reading**

1. Clear bit 29 of `0x8840`.
2. `0x9170` = `10` + channel; `0x9174` = 71.
3. Wait some microseconds after a change of channel.
4. Set bit 7 of `0x9170`. Wait while bit 6 is 1; it goes up a few instructions after the start, so do not look at once.
5. Read `0x9178`.

A conversion's length was not measured; our driver gives up after 5 ms. There is no interrupt line known for it. The full scale is probably the supply of the keys' resistors, since no key reads 1023 (I).

Whoever changes the channel while another reading runs spoils it: one owner at a time.
