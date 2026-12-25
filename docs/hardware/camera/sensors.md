# Image sensors

Two of the same kind, on one bus, **one at a time**: index 0 is the front lens, index 1 the selfie lens on the screen's side, whose picture is mirrored (M). ID `39` at register 1 of page 0, I2C address `42` to write and `43` to read. The type is not known by name: `39` is only what the register says. Ours:
[sensor.rs](../../../rust-sdk/apx/src/sensor.rs) (M), notes [sensor/notes.md](../../../re/sensor/notes.md) (F). The picture's way into RAM: [soc/capture.md](../soc/capture.md).

## Wires

I2C on PD13 and PD15 (**shared with the print head**), clock PD10, data and sync PD2–9, 11, 12, 14; power-down, active high: PD1 for index 0, `0x8868` bit 12 for index 1. Supply: selector 0 of `0x8868` ([clocks-power.md](../soc/clocks-power.md#analog-supplies-of-the-chip)).

## Start

1. After power-up, supplies and selector 0 on for **525 ms** (Julien Dorra, on a 211646; a program loaded into RAM finds them on for long).
2. Choose:
   - index 0: `0x8868` bit 12 on; 50 ms; PD1 output, low; 50 ms; high; 20 ms; low.
   - index 1: PD1 output, high; 50 ms; bit 12 off; 50 ms; on; 20 ms; off.
3. 50 ms; clock at 16 MHz on PD10 (`0x884c` 12:8 = 288 MHz / f − 1); I2C at 200 kHz; a stop on the bus; 20 ms.
4. Read register 1 of page 0 (`fd` = 0): `39`.
5. 1 ms; selector 0 at level `0e`; 1 ms; clock at 24 MHz.
6. Write the table: 349 pairs of register and value, 10 ms after the first. It is in the flash at `0x7f6bc` and in [stock_tables.rs](../../../rust-sdk/apx/src/stock_tables.rs).
7. Page 0 register `31` = `07` for index 0, `03` for index 1: orientation.
8. Then the capture.

The result: 640 x 480, YUV, about 12 pictures a second in normal light (M). The stock firmware knows three more kinds (IDs `3a`, `35`, `20`), all of 640 x 480: other makes of this camera may have them.

## Registers of the sensor

In pages chosen by register `fd`. The table and our code leave page 1. Meanings were found by trying, on another camera with the same ID (O, [camera-controls.md](../../../re/soc/camera-controls.md)); **on this camera only the ID, the table and the orientation have run**.

| Page, register | Meaning |
|---|---|
| 0, `01` | ID |
| 0, `03`, `04` | exposure in lines of 66.6 us, high byte first; keeps what is written only with the automatic off |
| 0, `05`, `06` | extra lines in each picture, high byte first: slows the rate |
| 0, `08`–`29` | timing. **Writing any stops the pictures**, and putting the value back does not start them |
| 0, `31` | bits 0 and 1 mirror; this camera's values above |
| 1, `02` | longest exposure of the automatic, in steps of 10 ms, 8 by the table. 3 or less gives 30 pictures a second, 4 25, 5 20, 8 12.4 |
| 1, `04` | gain |
| 1, `12` | contrast |
| 1, `18` | brightness, `40` by the table; **higher is darker** |
| 1, `32` | bit 0 automatic exposure, bit 4 automatic white balance |
| 1, `47`, `48`, `49` | colour effect: 0 for none |

## Traps

- Nothing on the I2C while the printer's supply is on; after a print set the I2C's pins up again.
- The other camera's sensor reset is PD0: here a motor phase.
- Changing the lens takes about a quarter of a second plus the table.
