# The stock firmware does not check the flash chip's ID

Found on 2026-12-23 in the disassembly (`stock-211646.dis`) and in the emulator; not observed on the camera.

- The ID is read once per boot. The routine at `0x02036fb8` sends command `9f` and returns the three bytes in `r11`. Its only direct
  caller is the start-up function, at `0x02002150`.
- The result is dropped: the next instruction calls `0x02038188`, which does not use `r11`. The ID is not compared, nor stored
  outside the routine's stack frame.
- The application sends `9f` nowhere else: all its SPI commands go through the byte sender `0x0202a094`, and the constants sent are
  `9f`, `06`, `05`, `03`, `02`, `20`, `d8` and `c7`. The BootROM and the flash before the application hold no `9f` constant either
  (a search for the constant only; that code was not read).
- In the emulator, the stock firmware was started with `--flash-id` `5e4015`, `856015`, `000000` and `ffffff`, 8 seconds each, no key
  pressed. A trace showed the read at 0.264 s; at 7.5 s the picture, RAM, registers and cycle count were identical in all four.

So the stock firmware should work with any 2 MiB chip that takes those commands, which fits the same model being sold with a Zbit
(`5e4015`) or a Puya (`856015`) chip.

## Our SDK

Since the same day, `apx_spi_init()` (`appotech-sdk/src/spi.c`) reports the ID (`apx_spi_info.jedec`) and accepts any. Before, it refused
chips it did not know. The size is the board header's, not the chip's.

The recovery flash writer does not check it either: `boot/flasher.c` erases and programs any chip whose ID ends in `15` (2 MiB) or `16`
(4 MiB), and stays inside that size. Its host side is `tools/rescue.sh` of the owner's DOOM fork, whose `restore` takes 2 MiB chips
only. A full restore to a modelled `856015` chip passed, with the real host and payload code; never tried on a camera. The third-party
[apxtool](https://github.com/matu6968/apxtool) (commit `ae9d505`; its flash writer is not copied here) refuses to write anything but a `5e4015`.

What still compares the ID: the flight recorder (`trace.c`, never built in here) and the Silvergear's own restore build of `flasher.c`.
