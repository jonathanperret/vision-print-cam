# What the stock flash holds

Stock firmware, build `20260302V3.6`, read in the [dump](../dumps/README.md). The flash chip itself and what any flash must hold are in the
hardware reference ([flash.md](../docs/hardware/camera/flash.md)); this is the map of the one the cameras are sold with.

## Map

Highest address on top.

| From | To | What |
|---|---|---|
| `0x1fa000` | `0x1fffff` | blank |
| `0x1f9000` | | index of the album of photos kept in the flash |
| `0x1f8000` | | **settings**: the stock firmware writes them itself |
| `0x07e600` | `0x1f7fff` | resources: record of the panel (`0x7e600`, its commands at `0x7e884`), sensors (`0x7ec54`), pictures, sounds, photo frames; photos; some blank parts |
| `0x002200` | `0x07e5ff` | the **application**, 994 sectors of 512 bytes, loaded to `0x02000000` |
| `0x000200` | `0x0021ff` | the **bootstrap** ([bootstrap.md](bootstrap.md)); within it, from `0x304`, a table that starts with `SFAT` and gives place and length of resources, the first two the panel's record and the sensors' |
| `0x000000` | `0x0001ff` | the **header** |

Place in the flash = place in RAM − `0x01ffde00`, for the application.

The header's bytes `0x00`–`0x4b`: `0000 0200`, `BLDR`, `00 01 05 00`, four zeros, the text `01234567`, `fd030000`, `c20b0000`, then the fields
`02000000` (load), `11` (first sector), `3e2` (sectors), `0` (entry: the bootstrap), `01234567`, `01234567`, `00 08 00 00`, `0f c0 13 03`, `5`,
`00080010`, `00000203`. What the two words at `0x18` are is not known; the ROM does not read them.

## Resources

| At | What |
|---|---|
| `0x7e600` | panel: bus settings, size, `0x24c` bytes |
| `0x7e704` | the 24 filter words of the sensor input's scaler |
| `0x7e884` | panel: commands of the set-up, as pairs of words (kind, value): kind 0 a command, 1 data, 3 a wait in ms; `ffffffff` ends |
| `0x7ec54` | sensors: four records of 72 bytes from `0x7ec94` (place of settings, place of table, ID, addresses) |
| `0x7f6bc` | the table for sensor `39`: 349 pairs (register, value), then `ff ff` |

The formats of the other resources are not described; the pictures are JPEG files (38 of them, firmware artwork).

Tables in the application that the reference gives in full, by their place in RAM: the screen scaler's eight filter words `0x0206ad54`; the sound
filter `0x0206a32c` (27 values of 16 bits, high byte first); the key table `0x02078894`; the pin selectors `0x0206a26c`; the order of access to
the RAM `0x0206a20c`. The JPEG block's filter words are not a table: they are constants in the code around `0x0203195c`, `0x02031fb4` and
`0x0203264c`.

## With another program in the flash

A camera whose flash was given our application keeps header, bootstrap, settings and album at the same places ([flash-replacement.md](flash-replacement.md)).

## Traps

- Header, bootstrap and application have no checksum that is checked.
- The stock firmware **replaces the whole flash** by a file `DestBin.bin` of a card's root folder at power-on, with no check ([stock-updater.md](stock-updater.md)).
- A dump of a used camera may hold someone's photos.
