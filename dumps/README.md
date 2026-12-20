# Stock flash image

`stock-flash.bin` is the complete 2 MiB SPI flash of one Vision "Print Camera", model 211646 (sold by Action, article
3222538), read over USB with `tools/camdump.py` on 2026-12-20. It was read twice with identical results.

    sha256 10a80f9bdc0a1333d26387b8885d9f05381e58f366f6cab7aa3cb02969e7987c

It holds the manufacturer's firmware (build strings `Ax3295B-V3.0`, `20260302V3.6`) and its artwork: photo frames,
backgrounds, logos and icons. No photos taken with the camera: its 38 JPEG images were all checked to be firmware
artwork before publication.

**Why it is here.** It is published for interoperability, research and education: it is what the analysis in this
repository (`re/`) works from, what lets the emulator (`emu-rs/`) be checked against the original firmware, and the
image to put back if a camera's flash is ever damaged. The firmware and its artwork remain the property of their
authors; nothing in this repository's MIT licence applies to this file. If you hold rights in it and object to its
presence here, please open an issue.

Flash layout, as read from the image: a `BLDR` header, the asset table `SFAT` at `0x304`, the application at
`0x2200` (994 sectors, loaded to RAM `0x02000000`). See `AGENTS.md` for what is known about it.
