# Stock flash image and BootROM

`stock-flash.bin` is the complete 2 MiB SPI flash of one Vision "Print Camera", model 211646 (sold by Action, article
3222538), read over USB with `tools/camdump.py` on 2026-12-20. It was read twice with identical results.

    sha256 10a80f9bdc0a1333d26387b8885d9f05381e58f366f6cab7aa3cb02969e7987c

It holds the manufacturer's firmware (build strings `Ax3295B-V3.0`, `20260302V3.6`) and its artwork: photo frames,
backgrounds, logos and icons. No photos taken with the camera: its 38 JPEG images were all checked to be firmware
artwork before publication.

`bootrom.bin` is the 64 KiB BootROM of its JT5295 chip (sha256 `f5b68ff45bff5f4f21c49008ed0a4bcbab01f2a2cb5aeff8f832ee41be460e39`):
the image published by the [apxtool project](https://github.com/matu6968/apxtool) (in its `research/` folder), found byte-identical to this camera's. The emulator, and its web
page, start the stock firmware from it. Its first KiB is zeros, as loads give on the camera.

`bootrom-hidden.bin` is that first KiB, `0x100000` to `0x1003ff`, as the CPU runs it. It cannot be loaded, so it was got out of this camera word by word, by
running each one and looking at what it did (`re/bootrom-hidden.md`). Of five words only the effect is known, and their exact bits are inferred:
`0x100054`, `0x100058`, `0x100070`, `0x100074` and `0x100078`.

**Why it is here.** It is published for interoperability, research and education: it is what the analysis in this
repository (`re/`) works from, what lets the emulator (`emu/`) be checked against the original firmware, and the
image to put back if a camera's flash is ever damaged. The firmware, its artwork and the BootROM remain the property of their
authors; nothing in this repository's MIT licence applies to these files. If you hold rights in them and object to their
presence here, please open an issue.

Flash layout, as read from the image: a `BLDR` header, the asset table `SFAT` at `0x304`, the application at
`0x2200` (994 sectors, loaded to RAM `0x02000000`). What is known about it: `re/stock-flash.md`.
