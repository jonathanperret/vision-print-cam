# Test kit

- `docs/hardware/`: the hardware reference of the camera. Start at `docs/hardware/README.md`.
- `emu/vpcemu`: the camera's emulator, built for Linux x86-64; `emu/README.md` describes it. Run it from this folder (`emu/vpcemu --root . ...` if it asks where `dumps/` is).
- `dumps/bootrom.bin`: the chip's BootROM, which the emulator runs. There is no flash image: use `--no-flash` or one you make.

Links in these pages that lead outside these folders lead nowhere here.
