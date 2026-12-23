# Image sensors of the Vision Print Camera 211646: what the stock firmware does

Static analysis of `dumps/stock-flash.bin` only (2026-12-20). Nothing here was tried on the camera.
Addresses are RAM addresses in `re/stock-211646.dis` (flash offset = RAM - 0x01ffde00). "= vision X" means the
function is instruction-for-instruction identical to the Action Vision's X (`re/lookup.py`); "~ vision X"
means identical except for call targets and data addresses (`re/sensor/fdiff.py`).

Tools: `fn.py` (dump a function, list callers), `fdiff.py` (diff two functions), `sprs.py` (who touches an
SPR range), `sensors.py` (parse the sensor resource and compare with the SDK table).

## Two sensors, one bus

- `cmos-sensor` ioctl `0x2000000f` (0x02002584) calls sensor init 0x02049048, then 0x0203a99c (DVP set-up),
  0x0202f370 (= vision 0202ae54), 0x0202feb0(1) (= vision 0202b994, capture enable).
- Selection global: byte at 0x02082e50 (bss, so 0 at boot). 0x02049570 toggles it 0 <-> 1, clears the cached
  profile (0x02082e58) and re-runs init; called from the UI at 0x02009384 and 0x0200f5e0.
- Init, index 0: `8868` selector 1 on (code 20); 50 ms; PD1 output low; 50 ms; PD1 high; 20 ms; PD1 low.
- Init, index 1: PD1 output high; 50 ms; selector 1 off; 50 ms; on; 20 ms; off.
  The two sequences mirror each other, so PD1 is the active-high power-down of sensor 0 and the SoC output
  controlled by `8868` bit 12 (level code 20 in bits 11:7, helper 0x020275f0 selector 1) plays the same role
  for sensor 1. That it is a power-down net and not something else is an inference from the symmetry.
- Then for both: 50 ms; DVP pins 0x0202f3a4 (= vision 0202ae88); MCLK 16 MHz 0x0202f428 (= vision 0202af0c);
  I2C 0x020332d8 (= silver 02034fa0) -> 0x0202b588 (= vision 02026f7c) with 200000 Hz: `9090 = 143`.
- Which lens is index 0 is not in the firmware. Per-sensor orientation callbacks get the index
  (id 39: page 0 reg 31 = 07 for index 0, 03 for index 1; id 35: reg 17 = 15 / 14; id 20: reg 4a = 00 / 08).

## Sensor resource (SPI 0x7ec54)

Header: table offset 0x40, size 288, record 72 -> 4 records at 0x7ec94. Record: config offset, config
length, table offset, table length (all relative to 0x7ec54), and at +64: id, write address, read address,
address bytes, data bytes, id register (16 bit at +70). Probed in this order, at 16 MHz:

| id | write/read | id reg | config SPI | table SPI | pairs | MCLK | 8868 sel 0 code | b000 | callback |
|---|---|---|---|---|---|---|---|---|---|
| 3a | dc/dd | fc | 0x7edb4 | 0x7ef34 | 139 | 24 MHz | 0x12 | 0x286 | none |
| 35 | 78/79 | f1 | 0x7ee14 | 0x7f04c | 682 | 24 MHz | 0x10 | 0x284 | 0x02049664 |
| 20 | dc/dd | fc | 0x7ee74 | 0x7f5a4 | 138 | 20 MHz | 0x14 | 0x286 | 0x020496ac |
| 39 | 42/43 | 01 | 0x7eed4 | 0x7f6bc | 349 | 24 MHz | 0x0e | 0x286 | 0x020496f4 |

All four configs say 640 x 480. The id 39 table equals the SDK's `camera.c` `sensor_setup` (698 bytes)
except two entries on page 1: `cb 30`, `cc 30` here, `cb 3c`, `cc 3c` in the SDK. No match -> built-in
"NULL" profile at 0x0206c530/0x0206c578 (type 255, test pattern path).
Which of the four is fitted cannot be read from the dump.

After a match: 1 ms; `8868` selector 0 on with the config's byte 44; 1 ms; MCLK from config word 1; table
written pair by pair (10 ms after the first), until `ff ff`; 0x02032cf0 stores config and record for the DVP set-up.

## Capture path

0x0203a528 ~ vision 02035ed8 (173 instructions, only addresses differ): `b000` built from the config
(type 3 -> 0x80, byte 32 -> bits 9:8, byte 36 -> bit 2, byte 40 -> bit 1), `b01c = 01df027f`.
All the low-level b0xx functions are = vision (0202f274, 0202f2e4, 0202f370, 0202f534..0202f990, 0202fbb0,
0202fcf8, 0202fe4c, 0202fe74, 0202feb0, 02030bc0, 020314a8); the interrupt handler 0x0202efa8 ~ vision
0202aa8c and the scaler 0x0202f9d4 ~ vision 0202b4b8. The 24 scaler filter words of the SDK's Action Vision
branch are in this flash at 0x7e704 (panel record + 0x104; copies at 0x7e764 and 0x7e7c4).

## Pins that are not the sensor's on this board

Printer driver (init 0x0204a9dc from boot, motor-off 0x0204a454): PD0, PE10, PA3, PE11 are driven together
(four motor phases by the look of it), PB6 is its enable, PB5 and PA9 also belong to it.
**PD0 is the Action Vision's sensor reset: the SDK's non-Silvergear camera path pulses it high for 50 ms.**
The print functions (0x0204ae8c, 0x0204b054) drive PD13 and PD15 (the sensor I2C pads) low as GPIO outputs
for the duration of a print; their callers re-run the I2C init 0x020332d8 afterwards.
No sensor function touches PB0 (lamp), PE15 or the screen pins.

PE15: ad-key ioctl `0x2000000d` reads it (boot, 0x02000244), `0x2000000e` drives it low; ad-key open and
battery open make it an input; lcd open drives it low. Role still not established.
