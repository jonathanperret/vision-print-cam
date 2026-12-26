# Stock firmware: where its routines are

Addresses in the application of `dumps/stock-flash.bin` as loaded in RAM, read from the disassembly (`prepare.py`).
For work on the stock firmware itself (the ways into it, comparing a driver with it); a program of ours calls none of them.

- Header `BLDR`; application at flash `0x2200`, 994 sectors, loaded to RAM `0x02000000`
  (`RAM = flash offset + 0x01ffde00`). Asset table `SFAT` at `0x304`. Build strings `Ax3295B-V3.0`, `20260302V3.6`.
- Text log: UART at 115200 on PA7, from power-on; in the emulator a normal boot prints only `PSRM:`, `4MB`, `pass` and `RC128k`.
  The application's other messages are JPEG register dumps and memory pool errors.
- Device table at RAM `0x020787bc` (name, open, ioctl): battery `2002a78/20026ec`, sd-card
  `2002428/2002690`, lcd `2002640/20029c8`, usb `2002618/20025d0`, led `20024fc/2002954`, cmos-sensor
  `-/2002584`, ad-key `2002440/2002f6c`, ir `2002540/2002894`.
- Helpers: `gpio_configure(group, mask, input, pull)` `0x0203300c`, `gpio_write(group, mask, level)`
  `0x02033238`, `gpio_read` `0x02033260`, ADC read `0x02032c74`, power chip read/write `0x0202a854`/`0x0202a8dc`,
  delay ms `0x020272d8`. GPIO groups 0..4 are banks A..E; masks are bit masks, not pin numbers.
