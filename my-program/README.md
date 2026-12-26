# Key reader: keys over the UART

A small program for the emulator. It reads the seven keys through the ADC (channel 3, the resistor ladder),
and prints the name of each key that goes down or up over the UART (PA7, 115200 baud). Timer 0 (the 32768 Hz
counter) paces the sampling at about 1 ms. It feeds the watchdog on every pass, so it runs for as long as wanted.

Devices used: pin mux and clock gates, UART (output), ADC (keys), timer 0 (pacing), watchdog (feed).

## Files

- `make.py`: encodes the program (OpenRISC, little endian, no delay slots) and writes `keys.bin`. No assembler
  is needed: the instructions are encoded directly in the script. Run `python3 make.py keys.bin`.
- `keys.bin`: the built program, 576 bytes, to be loaded at `0x02000000`.

## Build and run

```
cd my-program && python3 make.py keys.bin
cd ../emu && cargo build --release -p vpcemu
target/release/vpcemu --ram 2000000:../my-program/keys.bin --entry 2000000 --seconds 4 \
    --key 1:UP:0.4 --key 1.8:SHUTTER:0.3 --key 2.5:PRINT:0.3 --key 3.2:POWER:0.3
```

## What I saw

The run above (scripted key presses, emulated seconds). The UART lines came out as:

```
[uart    0.0000s] camera keys over UART (ADC 3, timer 0)
[uart    1.0006s] UP
[uart    1.4003s] -
[uart    1.8011s] SHUTTER
[uart    2.1003s] -
[uart    2.5012s] PRINT
[uart    2.8004s] -
[uart    3.2001s] POWER
[uart    3.5005s] -
```

Each key was named when pressed, and `-` when released. No watchdog reset happened in the 4 s run.
An earlier run without the watchdog feed stopped at 1.82 s with "watchdog expired", which is why the feed is there.

## Limits

- Only single keys were tried; the key-pair table in the hardware reference was not used.
- Thresholds are the midpoints between the "take as" values of the keys (keys.md), not calibrated for this camera.
- Nothing was run on a camera.
