# What the flash holds

2 MiB, erased by sectors of 4 KiB. The controller: [soc/spi-flash.md](../soc/spi-flash.md). The chip is a Zbit (`5e4015`) or a Puya (`856015`): same size and commands, and no firmware checks which ([flash-id.md](../../../re/flash-id.md)).

## Map

Highest address on top. Stock firmware, build `20260302V3.6` (F, from the [dump](../../../dumps/README.md)).

| From | To | What |
|---|---|---|
| `0x1fa000` | `0x1fffff` | blank |
| `0x1f9000` | | index of the album of photos kept in the flash |
| `0x1f8000` | | **settings**: the stock firmware writes them itself |
| `0x07e600` | `0x1f7fff` | resources: record of the panel (`0x7e600`, its commands at `0x7e884`), sensors (`0x7ec54`), pictures, sounds, photo frames; photos; some blank parts |
| `0x002200` | `0x07e5ff` | the **application**, 994 sectors of 512 bytes, loaded to `0x02000000` |
| `0x000200` | `0x0021ff` | the **bootstrap**; within it, from `0x304`, a table that starts with `SFAT` and gives place and length of resources, the first two the panel's record and the sensors' |
| `0x000000` | `0x0001ff` | the **header** ([soc/boot.md](../soc/boot.md#the-header)) |

Place in the flash = place in RAM − `0x01ffde00`, for the application.

## Resources a program can use

| At | What |
|---|---|
| `0x7e600` | panel: bus settings, size, scaler words (`0x7e704`), `0x24c` bytes |
| `0x7e884` | panel: commands of the set-up |
| `0x7ec54` | sensors: four records of 72 bytes from `0x7ec94` (place of settings, place of table, ID, addresses) |
| `0x7f6bc` | the table for sensor `39`, 698 bytes |

The formats of the other resources are not described here; the pictures are JPEG files.

## With another program in the flash

A camera whose flash was given our application keeps header, bootstrap, settings and album at the same places; the work on it is on the branch `check/flash-boot`.

## Traps

- Header, bootstrap and application have no checksum that is checked.
- The stock firmware **replaces the whole flash** by a file `DestBin.bin` of a card's root folder at power-on, with no check ([stock-updater.md](../../../re/stock-updater.md)): never leave one there.
- A dump of a used camera may hold someone's photos.
- Sector writes wear the flash; keep changing data on the card.
