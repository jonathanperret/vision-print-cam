# The BootROM, as pseudocode

All of the ROM's code (`0x100000`–`0x1060cb`) and its tables (to `0x10690b`), routine by routine. What it means for a program is in [boot](boot.md); this page is for the details.

**How it is known.** F throughout: read in a dump of the ROM, which has no names: names of routines, variables and bits are ours. The first KiB reads as zeros and was worked out on the
camera (M). What was also seen on a camera is said where it stands. Code for parts this camera does not have (NAND flash, clocked port, a RAM chip on
`RAMSET_00` (`0x98c0`)) was only read. [check_bootrom.py](check_bootrom.py) checks that no routine of the ROM is missing here.

**How it is written.** C, shortened. `R[x]` is special register x; `m8`, `m16`, `m32` are memory; numbers in code are hexadecimal with `0x`, else decimal. `V` is the ROM's variables at `0x4f74`; `feed()` is `R[0x880c] = 0x5001d`, the watchdog.
`delay(n)` counts n turns of a loop that feeds the watchdog. Left out: saving of registers, and `feed()` in loops that only wait, but where its absence matters. The address before a routine is its entry.

## Map

| Addresses | What |
|---|---|
| `0x100000`–`0x1003ff` | hidden: entry table, flash key, start-up |
| `0x100400`–`0x100477` | the rest of the start-up loop |
| `0x100478`–`0x100847` | finds a header, loads, starts |
| `0x100848`–`0x100b83` | LZO decompressor, not called by the ROM |
| `0x100b84`–`0x1016db` | flash, NOR and NAND |
| `0x1016dc`–`0x101f43` | SD and MMC card |
| `0x101f44`–`0x102f13` | USB loader: disk commands, control requests |
| `0x102f14`–`0x103363` | Intel HEX loader for the serial port |
| `0x103364`–`0x10392b` | the nine sources |
| `0x10392c`–`0x104a9b` | serial port, factory words (probably eFuse), PMIC, RAM chips, clocks, entries, services for a header's code |
| `0x104a9c`–`0x105017` | flash port and card port, the lowest level |
| `0x105018`–`0x105f73` | the two USB controllers |
| `0x105f74`–`0x1060cb` | `memcpy` |
| `0x1060cc`–`0x10690b` | tables |

## Variables

At `0x4f74`; the offset is the one in the code. The stack is below `0x4f6c`.

| Offset | Address | Name here | What |
|---|---|---|---|
| 0, 4, 8 | `4f74` | `key_a`, `key_b`, `key_c` | what the flash key is made from: first sector, word `+0x30`, third part. The low half of `key_b` is also the CRC wanted. The start-up puts the first factory word (XORed) in `key_c` |
| 12 | `4f80` | `key_state` | `SPI0_KEY` (`0x9268`) as it was before a page command |
| 16 | `4f84` | `base` | sector where the header was found |
| 20 | `4f88` | `page_log2` | flash: 0 NOR, else NAND page size as a power of 2. Card: kind (word) |
| 21 | `4f89` | `mode` | flash: see below |
| 22, 23 | `4f8a` | `dummies`, `dummy` | bytes sent after the address: how many, which |
| 24 | `4f8c` | `size` | card, or `0x400` for the flash: partitions that begin beyond are not tried |
| 28–31 | `4f90` | `cmd_status`, `status_reg`, `cmd_page`, `cmd_read` | flash commands: `0f c0 13 03`. Card: word 28 is its address (RCA) |
| 32, 36 | `4f94` | `map_a`, `map_b` | settings of the mapped flash window |
| 40, 44, 46 | `4f9c` | `entry`, `tries`, `pins` | start-up loop: the table entry in use, and its two others, kept here during a source |
| 48, 52, 56 | `4fa4` | `fact0`, `fact1`, `fact2` | factory words; `fact0` is kept XORed with `5e0651f1` |
| 60 | `4fb0` | `usb` | USB flags: bit 1 the OUT endpoint is stalled, bit 17 the IN one; bit 0 waiting for the computer to reset after a bad command; bit 16 high speed |
| 64–67 | `4fb4` | `ep0`, `new_address`, `config`, `state` | control endpoint: 0 idle, 1 sending; address to take; configuration; 1 reset, 2 addressed, 3 configured |
| 68, 72 | `4fb8` | `tx`, `tx_left` | control endpoint: what is left to send |
| 74, 75 | `4fbe` | `itf`, `alt` | interface and alternate setting |
| 76–83 | `4fc0` | `setup` | the request received: type, request, value, index, length |
| 84, 86 | `4fc8` | `out_max`, `in_max` | packet size of the bulk endpoints: 512 or 64 |
| 88 | `4fcc` | `regs` | table of the controller's register numbers |
| 92–122 | `4fd0` | `cbw` | the disk command received: 31 bytes. Its byte 12 (104) becomes the status of the answer |
| 123 | `4fef` | `second` | 1: the second USB controller |
| 128 | `4ff4` | `csd` | in a long reply of the card, which the port writes from `0x4ff0` |
| 136 | `4ffc` | `crystal` | not 0: a crystal gives the clock |

`mode`, from the header's byte `0x39` (`0x08` in the cameras as sold):

| Bit | Meaning |
|---|---|
| 1:0 | lines the flash sends data on, less one, as the port counts them |
| 2 | those lines also for the address |
| 3 | read by DMA; else byte by byte |
| 5 | one more address byte, the highest |
| 6 | the address byte 23:16 is **not** sent |
| 7 | in the header: a wrong CRC makes the header invalid. Before a header is read the flash source sets it, to say "flash, not card". Nothing else looks at it |

## Entries

The first words of the ROM are jumps, two words apart (the second is a zero word), so other code can call what follows them.

| Entry | Goes to | What |
|---|---|---|
| `0x100000`, `0x100008` | `0x1025e4`, `0x102620` | USB: move the data of a command |
| `0x100010` | `0x104864` | reset |
| `0x100018` | `0x1020f8` | USB: send the status |
| `0x100020`, `0x100028` | `0x101f44`, `0x10200c` | USB: receive, send |
| `0x100030`, `0x100038` | `0x10220c`, `0x102254` | USB: receive, send, then the status |
| `0x100040` | `0x100c44` | keep a header's key words |
| `0x100048` | `0x103d94` | set up a RAM chip |
| `0x100050` | `0x104878` | interrupt |
| `0x100060`, `0x100068` | `0x100174`, `0x100198` | flash key before and after a read |

## Start-up

```c
0x104864 reset():
    r1 = 0x4f6c;  goto start                       // 0x100300

0x100300 start:                                    // hidden, M
    R[0x8850] |= 1;  R[0x8848] &= ~3               // off the PLL
    use_crystal_pins()                             // 0x103c74
    read_factory_words()                           // 0x1039d0
    unscramble_factory_word()                      // 0x100b84
    set_third_key(V.fact0)                         // 0x100bbc
    code = 5                                       // sample the pins, begin at the last entry
    for (;;) {                                     // 0x10037c
        feed();  r1 = 0x4f6c
        if (code & 1) pins = sample_pins()         // 0x103c9c
        switch (code >> 1 & 3) {
            case 1: e = &sources[1]; break
            case 2: e = &sources[9]; tries = 0; break
            case 3: if (e != &sources[1]) e--; break
        }                                          // 0: the same entry again
        switch (code >> 3 & 3) {                   // 0x100400
            case 1: tries = 0; break
            case 2: tries++; break
        }
        if (tries >= e->tries)                code = e->when_used_up
        else if ((pins & e->mask) != e->want) code = e->when_not_wanted
        else { V.entry = e; V.tries = tries; V.pins = pins
               code = e->routine() }               // the registers are taken back from V
    }

0x103c74 use_crystal_pins():  write_table(0x10657c)              // the pull-down of PB1 off
0x100b84 unscramble_factory_word():  V.fact0 ^= 0x5e0651f1
0x100bbc set_third_key(k):  V.key_c = k

0x103c9c sample_pins():
    if (!(R[0x8878] & 0x8000)) return 0
    R[0x8878] &= ~0x8000                           // once only
    R[0x2804] = R[0x8808];  if (!(R[0x8808] & 1)) return 0
    write_table(0x106568);  delay(200)
    R[0x2804] = R[0x8010] >> 8 & 4 | R[0x8000] & 8 // PE10, PA3
    pins = R[0x2800] = R[0x2804] & 0xc
    write_table(0x106554)
    return pins | 2
```

`sources` is at `0x106234`, 16 bytes each: routine, mask, wanted (16 bits), code when the pins are not the wanted ones (16 bits), tries, code when they are used up. For all nine: 1 try, `when_used_up` 0; `when_not_wanted` is 6 but for the USB
loader, where it is 0. **Code 6 means the entry before**, and is what a source returns when it finds nothing. Since none of the ROM's own sources asks for another try, "used up" does not happen.

Entries are numbered from 1.

| # | Routine | Mask, wanted | Source |
|---|---|---|---|
| 9 | `0x103364` | `e`, `2` | clocked port |
| 8, 7 | `0x103484`, `0x1035e4` | `e`, `6` and `a` | second SPI |
| 6 | `0x103730` | `e`, `e` | serial port |
| 5, 4 | `0x1037bc` | none | flash |
| 3 | `0x1037f8` | none | flash, other pins |
| 2 | `0x103834` | none | card |
| 1 | `0x10385c` | none | USB |

## Header: find, load, start

One routine for the flash and the card. `read(to, sector, count, key)` returns 0 if all went well; `close()` lets go of the pins.

```c
0x100478 start_from(read, close):
    todo = (u32 *)0x4c00;  todo[0] = 0             // sectors to look at, last in first out
    seen_end = (u32 *)0x4800                       // sectors whose partitions were taken
    V.key_state = 0
    while (todo >= 0x4c00) {
        sector = *todo
        s = (u8 *)0x4a00
        if (read(s, sector, 1, 0) != 0) goto next
        at = 0
        if (s[0] == 0xeb) at = (s[1] + 17) & ~15   // behind the x86 jump of a FAT boot sector
        if (s[0] == 0xe9) at = (s[1] + 18) & ~15
        h = s + at
        if (m16(h + 2) != 2 || m32(h + 4) != 'BLDR') goto partitions
        if (m16(s + 510) != 0xaa55 && m16(h + 14) != 0xaa55) goto next
        if (!(h[10] & 4) && sum of the 512 bytes of s, 8 bits, != 0) goto next
        V.base = sector
        if (m16(h) != 0) { entry = h; goto enter } // the header is itself the program

        f = h + (h[9] + 1) * 16                    // the fields: h + 0x20 when h[9] is 1  
        V.key_a = f[0x04];  V.key_b = f[0x10]
        if (h[10] & 2) V.key_c = f[0x14] ^ f[0x18] ^ f[0x1c]
        if (V.mode & 0x80) {                       // from the flash
            m32(&V.page_log2) = f[0x18]            // page_log2, mode, dummies, dummy
            m32(&V.cmd_status) = f[0x1c]
            V.map_a = f[0x24];  V.map_b = f[0x28]
            R[0x924c] = f[0x20]                    // divider of the flash clock
        } else
            R[0x9888] = f[0x20]                    // of the card's
        if (h[10] & 1)
            if ((f + 0x2c)(services /* 0x104a68 */, read) != 0) goto fail
        read(f[0x00], V.base + f[0x04], f[0x08], h[10] & 0x80 ? 10 : 0)    // its result is not looked at
        if ((u16)V.key_b != R[0x9260] && V.mode & 0x80) goto fail
        entry = f[0x0c]
    enter:
        stop_sampling()                            // 0x1044b4
        lock_factory_words()                       // 0x103ab4
        entry(V.base, entry, read, close)
        return its result                          // a program that returns gives the start-up its next code

    partitions:                                    // 0x100730
        if (todo >= 0x4dec || m16(s + 510) != 0xaa55 || seen_end == 0x4a00) goto next
        *seen_end++ = sector
        for (p = the 4th entry, s + 0x1ee; p >= s + 0x1be; p -= 16) {
            start = m32(p + 8)
            if (p[4] == 0 || start > V.size || start is in 0x4800..seen_end) continue
            *todo++ = start                        // written over the sector just looked at
        }
    next:
        *todo-- = 0
    }
fail:                                              // 0x1006d4
    close();  return 6

0x100c44 keep_key_words(h):                        // for others; the ROM does not call it
    f = h + (h[9] + 1) * 16;  V.key_b = f[0x10]
    if (h[10] & 2) V.key_c = f[0x14] ^ f[0x18] ^ f[0x1c]
```

- `close` is called on failure only: a program starts with the pins of its source still set, and gets `read` and `close` to go on with.
- The four partitions are put on the stack last one first, so the first is looked at first.
- **A wrong CRC**, with bit 7 of byte `0x39` set, ends in `fail` like a missing header, and the start-up goes on with the source before. **How the chip computes the CRC is not known.**
  Not tried on a camera.
- `fail` ends the search: other partitions are not tried after a header that was good but whose program was not.
- A card never sets bit 7 of `mode`: its CRC does not count.

### What a header's code can call

The code at `f + 0x2c` gets in r3 the address of a small routine, `0x104a68`, which jumps to the address found 12 bytes after the r3 it is given. So `r3 = services + n; l.jalr services` calls service n. The arguments are the words
that follow the call, and the service returns behind them.

| n | Address | What | Words after the call |
|---|---|---|---|
| 0 | `0x104a1c` | card: 4 data lines | none; it takes its return address from the stack, where nobody put it (I: a mistake, or for a call of another kind) |
| 4 | `0x1049a4` | set up a RAM chip, `0x103d94` | 3 |
| 8 | `0x104a50` | set the PLL, `0x1044d8` | 2 |
| 12 | `0x104a5c` | write registers, `0x10494c` | a table, up to its 0 |
| 16 | `0x1049f8` | wait: n turns | 1 |
| 20 | `0x1049b0` | `0x103e8c`: does nothing, returns `0x10` | 4 |
| 24 | `0x1049e0` | read sectors with the r14 of the caller: to, sector, count, key | 4 |
| 28 | `0x1049c8` | find the delay of a RAM chip, `0x1040ac` | 3 |
| 32 | `0x1049bc` | start the delay line, `0x103ea4` | 2 |
| 36 | `0x1049d4` | wait if the PMIC's mark is not the one given, `0x104434` | 2 |

A worked use of service 24: [boot.md](boot.md#code-before-the-load).

```c
0x104a68 services(p):  goto *(p + 12)
0x1049a4, 0x1049b0, 0x1049bc, 0x1049c8, 0x1049d4:  r3 = r9;  r9 += 12, 16, 8, 12, 8;  goto the routine
0x104a50:  r3 = r9;  r9 += 8;  goto set_pll
0x104a5c:  goto write_table(r9)                    // which returns the address behind the table
0x1049e0:  r3, r4, r5, r6 = the four words;  r9 += 16;  goto r14
0x1049f8:  n = the word;  r9 += 4;  do feed() while (n-- != 1)
0x104a1c:  if (card_app_width(V.rca, 2) == 0) card_port_wide()
0x104434 wait_unless(p):  if (power_mark() != p[1]) delay(2 * p[0])
0x103e8c, 0x1044a0, 0x104d48, 0x104d5c:  empty (the first returns 0x10)
```

## The flash key

`SPI0_KEY` (`0x9268`) is the key, `SPI0_KEYFB` (`0x9264`) its feedback, bit 5 of `SPI0_CON` (`0x9000`) the switch ([what it does](spi-flash.md#the-key)). The last argument of a read says what to do before (bits 1:0) and after it (bits 3:2).

```c
0x1001c4 set_key(k):  R[0x9268] = k;  R[0x9264] = 0xeff43caf;  R[0x9000] |= 0x20         // hidden, M
0x100174 key_before(V, n):  key_do(V, n & 3)                                             // hidden, M
0x100198 key_after(V, n):   key_do(V, (n >> 2 & 3) + 4)                                  // hidden, M
0x1000ec key_do(V, n):                                                                   // hidden, M
    1: key_restore(V)      2: key_make(V)      3: key_first(V)         0, 4: nothing
    5: key_keep(V)         6: key_off()        7: key_second(V)
0x100bdc key_restore(V):  set_key(V.key_state)
0x100c00 key_make(V):     k = V.key_a ^ V.key_b ^ V.key_c;  set_key(k ? k : 0x5e0651f1)
0x1000a4 key_first(V):    k = V.key_c;  if (k == V.key_b) k ^= 0x5e0651f1;  set_key(k)   // hidden, M
0x100080 key_second(V):   set_key(V.key_b)                                               // hidden, M
0x103b08 key_keep(V):     V.key_state = R[0x9268];  key_off()
0x103ad8 key_off():       R[0x9000] &= ~0x20
```

A program is read with 10: `key_make`, then `key_off`. The ROM uses no other value but 0.

## Flash

```c
0x1037bc flash():             write_table(0x10663c);  V.size = 0x400;  return flash_start()
0x1037f8 flash_other_pins():  write_table(0x1065dc);  V.size = 0x400;  return flash_start()
0x104a9c flash_close():       write_table(0x10658c)

0x1014c0 flash_start():
    m32(&V.page_log2) = 0;  m32(&V.cmd_status) = 0x0313c00f;  V.mode = 0x80
    flash_reset_nand()
    for (n = 10; n; n--) { s = nand_status();  if ((s & 3) != 1) break }
    if (s & 1) nand_page(1, 10)                    // still busy: load a page
    return start_from(flash_read, flash_close)

0x101484 flash_read(to, sector, count, key):
    return V.page_log2 ? nand_read(...) : nor_read(...)

0x101278 nor_read(to, sector, count, key):
    if ((to & 0x0f000000) == 0x04000000) { flash_map(sector, count);  return 0 }
    nor_command(sector)
    R[0x925c] = 0x06000000 + sector * 512
    key_before(V, key);  crc_on()
    flash_reader()(to, count)                      // 0x100eb4
    crc_off();  key_after(V, key)
    cs_high();  receive_off();  lines_one()
    return 0

0x101340 nand_read(to, sector, count, key):
    key_before(V, key)
    page = 1 << (V.page_log2 - 9)                  // sectors in a page
    n = min(page - (sector & page - 1), count)
    while (count) {
        count -= n
        if (key & 3) key_keep(V)
        if (nand_page(sector, 250)) return 1
        nor_command(sector & page - 1)
        if (key & 3) key_restore(V)
        flash_reader()(to, n)                      // `to` stays the same for each page
        sector += n
        cs_high();  receive_off();  lines_one()
        n = min(count, page)
    }
    key_after(V, key);  return 0
```

`nand_read` gives every page the same address (r24 is not moved on), so a program of more than one page would be written over itself (F; I: a fault of the ROM). It does not switch the CRC on either.

```c
0x100ef0 nor_command(sector):
    lines_one();  cs_low();  receive_off()
    spi(V.cmd_read)
    if (V.mode & 4) lines_many()
    if (V.mode & 0x20) spi(sector >> 15)
    if (!(V.mode & 0x40)) spi(sector >> 7)
    spi(sector * 2);  spi(0)
    for (n = V.dummies; n; n--) spi(V.dummy)
    lines_many();  receive_on()

0x100eb4 flash_reader():  return V.mode & 8 ? read_dma : read_bytes
0x100ca0 read_bytes(to, sectors):  for each byte { *to++ = spi(0xff);  feed() }
0x100d08 read_dma(to, sectors):    for each sector { sector_dma(to);  feed();  to += 512 }

0x100d68 flash_reset_nand():  cs_low();  spi(0xff);  cs_high()
0x100d94 nand_status():
    cs_low();  receive_off();  spi(V.cmd_status);  spi(V.status_reg)
    receive_on();  s = spi(0xff);  cs_high();  return s
0x100df0 nand_page(sector, turns):                 // 1: still busy
    cs_low();  receive_off();  spi(V.cmd_page)
    n = V.page_log2;  spi(sector >> n + 7);  spi(sector >> n - 1);  spi(sector >> n - 9);  cs_high()
    busy = n - 9                                   // what is returned if turns is 0
    while (turns--) { busy = nand_status() & 1;  if (!busy) break }
    return busy

0x1010c8 flash_map(sector, count):                 // the flash seen as memory at 0x06000000
    lines = R[0x9000] >> 8 & 3
    map_pins()
    if ((V.map_a & 0xc00) == 0xc00) map_pins_4()
    d = V.dummies ? (V.dummies * ((V.mode & 3) + 1) - 1) << 20 : 0
    R[0x9004] = d | 0x14 | (V.mode & 0x20 ? 0xc0000 | (V.mode & 3) << 10 : 0x80000)
              | (V.mode & 3 ? V.mode & 3 : lines) << 8 | (V.dummies ? 0x40 : 0)
    R[0x9008] = V.map_a & 0xfffff0
    if (!(V.map_a & 0xc00)) R[0x9008] |= lines << 8
    R[0x9270] = R[0x926c] = 0x1fffff
    R[0x9274] = V.dummy << 16 | V.cmd_read;  R[0x9278] = V.map_b
    R[0x9000] |= 2
    copy(0x04000000, 0x06000000 + sector * 512, count * 512)
    R[0x9000] &= ~2
0x101018 map_pins():    R[0x810c] |= 1;  R[0x804c] &= ~1;  R[0x9000] |= 0xa000
0x101068 map_pins_4():  R[0x8344] |= 0x300000;  R[0x8100] |= 0xc0;  R[0x8040] |= 0xc0;  R[0x8080] |= 0xc0

0x100fb4 copy(to, from, bytes):                    // DMA copy channel 0
    R[0x8900] = 8;  R[0x8900] = 1
    R[0x8904] = from;  R[0x8908] = to;  R[0x890c] = bytes - 1
    until (R[0x8900] & 2);  R[0x8900] |= 8
```

The bit fields of `SPI0_04` (`0x9004`) in `flash_map` are as the code shifts them; what they mean was not worked out.

```c
0x10155c spi_transfer(how, out, in):               // no caller in the ROM
    // how: bit 0 the other chip select, 1 feed the watchdog, 2 receive (else send `in`), 15:8 bytes to send, 23:16 bytes after them
    how & 1 ? cs2_low() : cs_low()
    if (n = how >> 8 & 0xff) { receive_off();  for each: spi(*out++) }
    if (n = how >> 16) if (how & 4) { receive_on();  for each: *in++ = spi(0xff) }
                       else         { receive_off();  for each: spi(*in++) }
    how & 1 ? cs2_high() : cs_high()
```

The port itself (`0x9000`: 1 mapped window or DMA, 4 CRC, 5 key, 7 receive, 9:8 lines, 14 and 15 chip selects):

```c
0x104b18 spi(b):          R[0x9250] = b;  R[0x9244] = 1;  until (R[0x9248] & 1);  return R[0x9250]
0x104ca0 sector_dma(to):  R[0x9000] |= 2;  R[0x900c] |= 0x85;  R[0x9254] = 127;  R[0x9258] = to
                          R[0x9244] |= 0x20000;  R[0x9244] |= 2;  until (R[0x9248] & 2)
                          R[0x9000] &= ~2;  R[0x900c] &= 0xfff3ff00
0x104ac4 receive_off():   R[0x9000] &= ~0x80
0x104af4 receive_on():    R[0x9000] |= 0x80
0x104b54 cs_low():        R[0x9000] &= ~0x4000
0x104b84 cs_high():       R[0x9000] |= 0x4000
0x104ba8 cs2_low():       R[0x9000] &= ~0x8000
0x104bdc cs2_high():      R[0x9000] |= 0x8000
0x104c00 lines_one():     if ((V.mode & 1) == 1) R[0x9000] &= ~0x300
0x104c48 lines_many():    if ((V.mode & 1) == 1) { R[0x9000] = R[0x9000] & ~0x300 | (V.mode & 3) << 8;  R[0x900c] = (V.mode & 3) << 8 }
0x103b34 crc_on():        R[0x9260] = 0xffff;  R[0x9000] |= 0x10
0x103b60 crc_off():       R[0x9000] &= ~0x10
```

So **`SPI0_260` (`0x9260`) is the CRC** of what comes in while bit 4 of `SPI0_CON` (`0x9000`) is set, started at `ffff` for each read (F for the use, I for the function).

## Card

```c
0x103834 card():  write_table(0x10670c);  return card_start()       // passes the table on in r3
0x101eec card_start(table):
    write_table(table)
    if ((kind = card_init()) == 0) { card_close();  return 6 }
    V.kind = kind
    return start_from(card_read, card_close)
0x104d70 card_close():  write_table(0x10669c)

0x101cc4 card_init():                              // 1 SD, bytes; 2 SDHC, sectors; 3 MMC, bytes; 4 MMC, sectors; 0 none
    card_port_on()
    if ((kind = card_kind(0)) == 0) return 0
    ask = {card_v1, card_v2, card_mmc}[kind - 1]   // table 0x1060cc
    for (n = 500; ; n--) {                         // until it is ready
        if (n == 0) return 0
        if (ask(0) == 0 && R[0x989c] & 0x80000000) break
        delay(40000)
    }
    if (kind == 3) {
        if (card_cid() || card_give_rca(0x10000) || card_csd(0x10000)) return 0
        rca = 0x10000
        size = size_v1(V.csd[0], V.csd[1]);  if (size == 0) kind = 4
    } else {
        if (kind == 2 && !(R[0x989c] & 0x40000000)) kind = 1
        if (card_cid() || card_ask_rca()) return 0
        rca = R[0x989c] & 0xffff0000
        if (card_csd(rca)) return 0
        size = kind == 1 ? size_v1b(V.csd[0], V.csd[1]) : size_v2(V.csd[0], V.csd[1])
    }
    V.kind = kind;  V.size = size;  V.rca = rca
    delay(40000);  card_select(rca);  card_port_fast()
    return kind

0x101b38 card_kind(rca):
    for (n = 5; n; n--) {
        card_idle()
        if (card_if_cond() == 0) { if ((u8)R[0x9898] == 8) return 2 }
        else {
            if (card_v1(rca) == 0) return 1
            card_idle();  if (card_mmc() == 0) return 3
        }
    }
    return 0

0x101990 card_read(to, sector, count, key):        // 0 good, 1 command refused, 2 no data, 3 errors
    key_before(V, key);  running = 0;  errors = 10
    while (count) {
        card_data_to(to, 512)
        if (!running) for (n = 10; ; n--) {
            if (n == 0) { result 1; goto out }
            if (card_read_many(V.kind & 1 ? sector << 9 : sector) == 0) break
        }
        if (card_data_wait()) { card_stop();  result 2;  goto out }
        if (R[0x9880] & 0x10000) {                 // bad data
            card_stop();  delay(80);  running = 0
            if (--errors == 0) { result 3; goto out }
        } else { to += 512;  count--;  sector++;  errors = 10;  running = 1 }
    }
    card_stop();  result 0
out: key_after(V, key);  return result

0x101be0 size_v2(a, b):   return ((a & 0x3f) << 16 | b >> 16) + 1 << 10                     // sectors
0x101c0c size_v1b(a, b), 0x101c68 size_v1(a, b):                                          // the same code twice
    return (((a & 0x3ff) << 2 | b >> 30) + 1) << (a >> 16 & 15) + (b >> 15 & 7) + 2 - 9     // C_SIZE, READ_BL_LEN, C_SIZE_MULT
```

Commands: `card_command(number + 0x40, argument, reply)`; reply 1 short, 2 none, 3 long, 5 short with busy. Not 0: no answer.

| Address | Name | Command |
|---|---|---|
| `0x10170c` | `card_idle()` | CMD0, reply 2 |
| `0x1016dc` | `card_mmc()` | CMD1 `40ff8000`, 1 |
| `0x101738` | `card_cid()` | CMD2, 3 |
| `0x101764` | `card_ask_rca()` | CMD3, 1 |
| `0x101790` | `card_give_rca(rca)` | CMD3 rca, 1 |
| `0x1017bc` | `card_select(rca)` | CMD7 rca, 5 |
| `0x1017e8` | `card_if_cond()` | CMD8 `1aa`, 1 |
| `0x101814` | `card_csd(rca)` | CMD9 rca, 3 |
| `0x101938` | `card_stop()` | CMD12, 5 |
| `0x101964` | `card_read_many(at)` | CMD18, 1 |
| `0x101840` | `card_app(rca)` | CMD55 rca, 1 |
| `0x10186c` | `card_v1(rca)` | CMD55, then CMD41 `ff8000` |
| `0x1018a8` | `card_v2(rca)` | CMD55, then CMD41 `40ff8000` |
| `0x1018e4` | `card_app_width(rca, w)` | CMD55, then, if bit 5 of its answer is set, CMD6 w; else 1 |

```c
0x104dbc card_command(c, argument, reply):
    R[0x9898] = c;  R[0x989c] = argument;  R[0x988c] = 0x4ff0
    R[0x9880] |= 0x10;  R[0x9884] = reply
    until (R[0x9880] & 0x20000);  R[0x9884] = 0x20000
    R[0x9880] &= ~0x10;  return R[0x9880] & 0x80000
0x104e48 card_port_on():     R[0x9880] = 0;  delay(200);  R[0x9880] |= 0x11;  R[0x9888] = 7;  R[0x9880] |= 2;  delay(20000)
0x104ee4 card_port_fast():   R[0x9880] &= ~2;  R[0x9888] = 1
0x104d98 card_port_wide():   R[0x9880] |= 4
0x104f78 card_data_to(to, bytes):  R[0x9890] = to;  R[0x9894] = bytes;  R[0x9884] = 0x8000;  R[0x9884] = 0x10
0x104f1c card_data_wait():   for (n = 0x2aaaa; n; n--) if (R[0x9880] & 0x8000) return 0
                             R[0x9884] = 0x8000;  return 1
```

## USB loader

```c
0x10385c usb():
    c = crystal_runs()                             // 0x10465c
    if (c) { pll_96();  V.crystal = 1 }
    else   { usb_clock_without_crystal();  V.crystal = 0 }
    stop_sampling();  lock_factory_words();  usb_phy_on()
    do {                                           // which controller has a computer?
        if (!(R[0x9840] & 0xc0000000)) { usb_first();  goto wait }
    } while (R[0xd800] & 0x300)
    usb_second()
wait:
    while (V.setup.type == 0) feed()               // until a request of a class or for an interface has come
    return disk()

0x1023ec disk():                                   // what it returns is the start-up's next code
    do {
        out_ready();  feed()                       // 0x1058fc
        do n = out_state(); while (!(n & 0x10000)) // waits for a packet, and does NOT feed the watchdog
        n &= 0xffff
        if (n != 31) { out_drop();  r = n }
        else {
            read the 31 bytes to V.cbw             // from FIFO 1, or usb_dma(0, &V.cbw, 0x100, 31)
            out_taken()
            if (V.cbw.flags & 0x80 || V.cbw.length == 0) { in_ready();  select(1) }
            if (V.cbw.signature != 'USBC') { stall_both();  return 31 }
            V.cbw.signature = 'USBS'
            r = disk_command(V.cbw.cdb[0])
        }
    } while (r == 0)
    return r
```

**The loader restarts the camera a few seconds after the last USB traffic** (M). `disk` waits for a command without feeding the watchdog, and the interrupt routine feeds it, so any traffic puts it off (F); that this is the reason is I.

After a command of a wrong length or signature, `disk` ends with that length as the start-up's next code (31 for the signature): not one meant as a code. 31 happens to say "the source before", which for the loader, the first in the table, is itself (F for the values).

```c
0x1022c0 disk_command(op):
    0x00: send_status(0);  return 0
    0x03: send_all(0x10610c, 18);  return 0        // REQUEST SENSE: "medium not present"
    0x12: send_all(0x1060d8, 49);  return 0        // INQUIRY: BuildWin Video050Loader 1.00
    0xcb: f = m32(cdb + 1);  a = m32(cdb + 5);  b = m32(cdb + 9)
          if (f) { f();  return 0 }
          send_status(0);  if (b) b();  return a   // a not 0: the loader ends, and a is the start-up's next code
    else: interrupts off;  stall_in(1);  interrupts on
          while (V.usb & 0x20000) feed()           // until the computer clears the stall
          send_status(1);  return 0

0x1025e4, 0x102620 disk_move():                    // the same code twice
    V.cbw.flags & 0x80 ? disk_move_in() : disk_move_out()
0x102530 disk_move_in():   if (b != -1) b(a, V.cbw.length, m32(cdb + 13));  send_all(a, V.cbw.length)
0x102584 disk_move_out():  receive(a, V.cbw.length);  if (b != -1) b(a, V.cbw.length, m32(cdb + 13))
                           V.cbw.length = 0;  send_status(0)
```

**Command `0xCB` is the whole of the loader**: bytes 1 to 4 of the command are the address of a routine, called with no arguments; it finds its own in the command, still at `0x4fd0`. With `f` = `0x100008` it moves data between the computer and address `a`
(bytes 5 to 8), in the direction of the command, and calls `b` (bytes 9 to 12) before sending or after receiving, unless it is `ffffffff`. With `f` = 0 it runs `b`. There is no limit on any address. The multi-byte fields are little endian, unlike in SCSI. The
commands in use: [programs.md](programs.md#1-over-usb-by-the-bootroms-loader).

```c
0x102254 send_all(p, n), 0x10220c receive_all(p, n):
    n = min(n, V.cbw.length);  V.cbw.length -= n;  send(p, n) or receive(p, n);  send_status(0)
0x1020f8 send_status(s):  V.cbw.flags = s;  send(&V.cbw, 13);  out_ready()

0x101f44 receive(p, n):
    out_ready()
    do {
        out_wait();  k = min(n, V.out_max)
        V.second ? usb_dma(0, p, 0x100, k) : read k bytes from FIFO 1
        n -= k;  out_taken();  p += k
    } while (n)
0x10200c send(p, n):
    in_ready()
    do {
        in_wait();  k = min(n, V.in_max)
        if (!V.second) write k bytes to FIFO 1
        else { memcpy(0x4440, p, k);  usb_dma(1, 0x300, 0x4440, k);  R[0xd808] = k << 8 | 0x20 }
        n -= k;  in_send();  p += k
    } while (n)

0x10229c out_drop():  out_taken();  stall_both()
0x102130 stall_both():
    V.usb |= 1;  stall_in(1);  stall_out(1)
    for (;;) {
        feed()
        if (!(V.usb & 1)) { send_status(0);  return }
        if (V.usb & 0x20000) stall_in(1)
        if (V.usb & 2) stall_out(1)
    }
```

`stall_both` stalls both endpoints again and again until the computer clears each stall, and ends only when bit 0 of `V.usb` is cleared: by a bus reset, or by CLEAR_FEATURE for endpoint 0. The class reset does not clear it.

### Control requests

```c
0x104878 interrupt():  save the registers a routine may change, and 0x0020, 0x0040;  usb_interrupt();  restore;  l.rfe
0x102eac usb_interrupt():
    feed();  i = selected()
    if (usb_events() & 4) usb_reset()
    if (tx_events() & 1) control()
    select(i)

0x102cc4 control():
    select(0)
    if (V.new_address) { set_address(V.new_address);  V.new_address = 0 }
    c = csr0()
    if (c & 4)    { csr0_write(0);  V.ep0 = 0 }    // a stall was sent; goes on
    if (c & 0x10) { csr0_setup_end();  V.ep0 = 0;  return }
    if (V.ep0 == 1) { control_send();  return }
    if (V.ep0 != 0 || !(c & 1)) return
    read 8 bytes to V.setup;  csr0_taken()         // first controller: from its packet memory, 0x8000
    t = V.setup.type
    if (t & 0x60) {
        if (t == 0x21) { if (V.state != 3) clear_stalls();  refuse() }   // class reset, refused
        if (t == 0xa1) { V.tx = 0x1061e4;  V.tx_left = 1;  control_send() }   // whatever the request: the answer to GET MAX LUN, 0
        return
    }
    switch (V.setup.request) {
        0: get_status      1: clear_feature   3: set_feature    5: set_address_later   6: get_descriptor
        8: get_config      9: set_config     10: get_interface 11: set_interface   else: csr0_last()
    }

0x10265c control_send():
    n = min(V.tx_left, 64)
    if (n) { V.second ? a copy at 0x4400, usb_dma(1, 0, 0x4400, n), R[0xd808] = n << 8 | 0x10 : write n bytes to FIFO 0;  V.tx_left -= n;  V.tx += n }
    if (n == 64) csr0_write(2)                    // more to come
    else { V.ep0 = 0;  csr0_write(10) }            // the last packet
0x102750 reply(p, n):  V.tx_left = min(n, V.setup.length);  V.tx = p;  V.ep0 = 1;  control_send()

0x102b1c get_descriptor():
    1: reply(0x1061f0, 18)
    2: reply(high speed ? 0x1061bc : 0x10617c, 32)
    3: i = value & 0xff;  if (i > 3) refuse();  p = m32(0x106120 + 4 * i);  reply(p, p[0])
    6: reply(0x1061e6, 10)
    7: reply(high speed ? 0x10615c : 0x10619c, 32)
    else: refuse()
```

**A fault of the ROM**: the table at `0x106120` has three strings, but string 3 is let through. Its "address" is then the first word of string 2, `0x00420316`, which is no memory we know of. This is likely what broke the next command when string 3 was asked for (I). **Do not ask
the loader for string 3**; from 4 on it refuses.

```c
0x1027a4 get_status():
    if (V.state == 1) refuse()
    device: 2 bytes, 1, 0    interface: 2 bytes 0, but refuse() if V.state == 2
    endpoint e: 1 if stalled (bit e of V.usb, or bit e ^ 0x90 when IN; endpoint 0: bit 2 of csr0), else 0
    others: refuse()
0x1028b8 clear_feature():  type 0: nothing;  type 2 and feature 0: stall off for the endpoint, its bit in V.usb cleared;  else refuse()
0x102964 set_feature():    type 2 and feature 0: stall_in(e) or stall_out(e);  else refuse()
0x1029e0 set_address_later():  if (V.state == 3) refuse();  V.state = value ? 2 : 1;  V.new_address = value;  csr0_last_taken()
0x102a40 get_config():     reply 1 byte, V.config
0x102c70 set_config():     V.config = value;  V.state = 3;  usb_events_on(5);  clear_stalls();  select(0);  csr0_last_taken()
0x102a80 get_interface():  reply 1 byte: V.alt if the request's index equals V.alt, else 0   // I: meant to compare with V.itf
0x102adc set_interface():  V.itf = index;  V.alt = value;  csr0_last_taken()
0x102c18 clear_stalls():   V.usb &= ~0x20002;  select(1);  in_flush();  select(1);  out_flush()
```

### The two controllers

The first is a Mentor MUSB at `0xa000`, register n at `0xa000 + 4 * n`; the ROM takes the addresses from a table (`0x106794`). The second (`V.second`) numbers some registers otherwise and is reached through a command register. The names below stand for both:

| Name | Number, first | Number, second | |
|---|---|---|---|
| `FADDR` | `0x00` | `0x00` | address on the bus |
| `INTRTX` | `0x02` | `0x02` | events of endpoint 0 and the IN endpoints |
| `INTRUSB`, `INTRUSBE` | `0a`, `0b` | `0x06`, `0b` | events of the bus, and which are wanted |
| `INDEX` | `0e` | `0e` | endpoint the next ones are for |
| `TXCSR`, `TXCSRH` | `0x12`, `0x13` | `0x11`, `0x12` | state of the IN endpoint, or of endpoint 0 (`CSR0`) |
| `RXCSR` | `0x16` | `0x14` | state of the OUT endpoint |
| `RXCOUNT` | `0x18`, `0x19` | `0x16`, `0x17` | bytes received |
| FIFO 0, FIFO 1 | `0x20`, `0x24` | by DMA | data |

```c
0x104fa8 second_write(n, v):  R[0xd810] = v << 8 | 0x80 | n
0x104fe0 second_read(n):      R[0xd810] = 0xc0 | n;  return R[0xd834] & 0xff
0x105018 usb_dma(out, to, from, n):                // second controller only
    R[0xd840] |= 1;  R[0xd840] &= ~4;  R[0xd840] |= out << 2
    R[0xd848] = from;  R[0xd84c] = to;  R[0xd850] = n - 1;  until (R[0xd844] & 1)     // no feed()

0x10508c select(ep):         INDEX = ep            0x1050dc selected():         return INDEX
0x105128 set_address(a):     FADDR = a             0x105178 usb_events():       return INTRUSB
0x1051c4 tx_events():        return INTRTX         0x105468 usb_events_on(m):   INTRUSBE = m
0x105210 csr0():             return CSR0           0x10525c csr0_write(v):      CSR0 = v
0x1052ac csr0_setup_end():   CSR0 |= 0x80          0x1052f4 csr0_taken():       CSR0 |= 0x40
0x10533c csr0_last():        CSR0 = 0x0a           0x105380 refuse():           select(0);  CSR0 = 0x60
0x1053d4 csr0_last_taken():  read RXCOUNT 8 times;  CSR0 = 0x48
0x1054b8 stall_in(ep):       select(ep);  TXCSR = 0x10;  V.usb |= 1 << ep + 16
0x10552c stall_out(ep):      select(ep);  RXCSR = 0x20;  V.usb |= 1 << ep
0x10559c in_unstall():       TXCSR = 0x40          0x1055e0 out_unstall():      RXCSR = 0x80
0x105624 in_flush():         TXCSR |= 0x48         0x10566c out_flush():        RXCSR |= 0x90
0x1056b4 out_taken():        select(1);  RXCSR &= ~1                           // second: = 0x10
0x105718 in_send():          TXCSR = 1
0x10575c out_wait():         until (RXCSR & 1), at most 0x1000000 turns
0x1057d0 in_wait():          until (!(TXCSR & 1)), the same                    // second: until TXCSR is 0
// `|=` is a plain write of the same value on the second controller
0x105854 out_state():        select(1);  return RXCSR << 16 | RXCOUNT, 16 bits
0x1058fc out_ready():        TXCSRH &= ~0x20       0x10596c in_ready():         TXCSRH |= 0x20

0x105ab4 usb_reset():
    if (V.second) return second_reset()
    V.usb = V.usb & ~0x10001 | (R[0xa004] & 0x10 ? 0x10000 : 0)   // high speed
    V.out_max = V.in_max = high speed ? 512 : 64
    V.ep0 = 0;  V.state = 1;  clear_stalls()
    R[0xa004] = 0x60
    for (p = 0x106778; p[0] != 0xff; p += 2) register p[0] = p[1]
0x1059b4 second_reset():   the same (never high speed), then writes to 0xd810: 0181 4891 80 8e 048b 0987 89 018e 4891 92 2090 9094 95 2093 018e

0x105bb8 usb_first():
    interrupts off;  V.usb = 0;  V.regs = 0x106794;  V.second = 0
    R[0x984c] = 0x8000;  R[0x9850] = 0x8040;  R[0x9854] = 0x8240      // packet memory
    usb_reset();  V.setup.type = 0;  R[0x4800] |= 0x8000;  interrupts on
0x105c68 usb_second():
    interrupts off;  V.usb = 0;  V.regs = 0x106854;  V.second = 1
    R[0xd818] = 0;  R[0xd81c] = 0x300;  R[0xd820] = 0x100
    second_reset();  V.setup.type = 0;  R[0x4800] |= 0x20000000;  interrupts on

0x105d20 usb_phy_on():
    R[0x884c] |= 0x80000000
    if (V.fact2 & 1) R[0x9840] |= 0x100
    R[0x9840] |= 0x10000;  delay(10)
    R[0x9840] = R[0x9840] & 0xfc0df3ff | 0x1000;  R[0x9840] |= 0x80;  delay(10)
    R[0x9840] |= 0x40;  delay(10000);  R[0x9840] |= 1;  delay(10);  R[0x9840] |= 4;  delay(1000)
    if (!V.crystal) { R[0x9870] &= 0x3fffffff;  R[0x9870] |= 0x80000000 }
    R[0x8850] &= 0xf7ffffff;  R[0x8850] |= 0x03000000;  R[0x8844] &= ~1
    R[0xd804] = 0x1f;  until (R[0xd804] & 8)
    R[0xd800] = 0xf0;  R[0xd808] = 0;  R[0xd80c] |= 0x1800
```

"Interrupts off" and "on" are bit 1 of register `CPU_SR` (`0x0018`).

## Serial port

```c
0x103730 serial():
    pll_96();  write_table(0x1062c4);  put('S');  stop_sampling();  lock_factory_words()
    do { feed();  if (R[0x908c] & 1) c = get_now() } while (c != ':')
    return hex_loader(put, get)

0x10392c put(c):      R[0x9088] = c;  until (R[0x908c] & 2)
0x10395c get():       until (R[0x908c] & 1);  c = R[0x9088];  R[0x908c] = 0x10;  return c
0x1039a8 get_now():   the same without waiting

0x1030c8 hex_loader(put, get):                     // Intel HEX, after its first ':'
    start = 0;  offset = 0;  errors = 0
    for (;;) {
        sum = 0;  n = hex_byte();  at = offset + (hex_byte() << 8 | hex_byte());  type = hex_byte()
        switch (type) {                            // table 0x106214
            0: do *at++ = hex_byte() while (--n);  hex_end();  break     // n = 0 is not provided for
            1: hex_end()
               if (errors) put(errors | 0x20)
               else { R[0x880c] = R[0x880c] & 0xff0ff | 0x500;  put('G')
                      if (!((c = start(put, get)) & 0x80)) return c }       // the start-up's next code
               errors = 0;  start = 0;  offset = 0;  break
            2: offset = hex_value() << 4;  break
            3: v = hex_value();  start = (v >> 16 << 4) + (v & 0xffff);  break
            4: offset = hex_value() << 16;  break
            5: start = hex_value();  break
            6: n = hex_value();  while (n--) put(*at++)       // not in the standard: sends memory
        }
    skip:                                          // 0x10331c
        until (get() == ':')
    }
0x102f14 hex_digit():   c = get();  '0'..'9', 'a'..'f', 'A'..'F': its value;  else { errors |= 1;  goto skip }
0x102fa0 hex_byte():    b = hex_digit() << 4 | hex_digit();  sum += b;  return b
0x102ff4 hex_end():     hex_byte();  if (sum & 0xff) { errors |= 2;  goto skip }
0x103054 hex_value():   v = 0;  while (n--) v = v << 8 | hex_byte();  hex_end();  return v
```

The errors go out as `!` (not a hexadecimal digit), `"` (wrong sum) or `#` (both). These routines hand over in r11 a small block of their caller's stack: where to go on an error, its stack, the reader, the sum.

## Clocked port and second SPI

```c
0x103364 clocked_port():
    R[0x880c] = R[0x880c] & 0xff0ff | 0x500;  R[0x8848] |= 0xc0;  R[0x8848] = R[0x8848] & ~3 | 1
    R[0x8000] |= 1;  R[0x8040] &= ~1               // PA0 says "ready"
    p = 0
    do 8 times: m16(p) = R[0x8804], p += 2  while (!(R[0x8000] & 8))   // PA3 high: the end
    R[0x8040] |= 4;  goto 0x10

0x103484 spi_slave():                              // source 8
    watchdog and clock as above;  R[0x8000] |= 1;  R[0x8040] &= ~1
    R[0x8344] = R[0x8344] & 0xfe3fffff | 0x400000
    R[0x9010] |= 0x30;  R[0x9018] = 0;  R[0x9020] = 0;  R[0x9010] |= 1
    R[0x8000] &= ~4;  R[0x8040] &= ~4
    R[0x9014] = 0;  until (R[0x9010] & 0x80);  a = R[0x9014]
    R[0x9014] = 0;  until (R[0x9010] & 0x80);  b = R[0x9014]
    R[0x901c] = a << 8 | b                         // starts the transfer to address 0
    until (R[0x9010] & 0x80);  R[0x8040] |= 1;  goto 0x10
```

`0x1035e4` differs: it calls `pll_96()` first and `stop_sampling()` at the end, writes `0x70` to `SPI1_CON` (`0x9010`) instead of `0x30`, and leaves PA2 alone. All three leave with the stack at `0xe9ff0`, an address at which this chip is not known to have memory.

## Clocks, power, RAM chips

```c
0x10494c write_table(p):                           // returns the address behind the table
    while (a = *p) { feed()
        if (a & 1) { R[a - 1] = R[a - 1] & ~p[1] | p[2];  p += 3 }
        else       { R[a] = p[1];  p += 2 } }
    return p + 1

0x1039d0 read_factory_words():
    R[0x9948] = 10;  R[0x9944] &= ~4;  R[0x9944] &= ~2;  R[0x9944] |= 1
    for V.fact0, V.fact1, V.fact2: { R[0x9940] = 0;  until (R[0x9944] & 8);  word = R[0x9940] }
    R[0x9944] &= ~1
0x103ab4 lock_factory_words():  R[0x9944] |= 0x200 // I: it is done before any program is entered
0x1044b4 stop_sampling():       R[0x8878] |= 0x2000

0x103b90 power_read(n):      R[0x88e0] |= 0x140;  R[0x88ec] = n;  while (R[0x88e0] & 8);  R[0x88ec] = 0;  while (R[0x88e0] & 8)
                             R[0x88e0] &= ~0x100;  return R[0x88ec] & 0xff
0x103c08 power_write(n, v):  the same with v sent second, nothing returned
0x104384 power_mark():       R[0x88e0] |= 0x100;  sends 0x52, 0, then four times 0;  returns the four answers, the first lowest

0x1044d8 set_pll(p):                               // p: 16-bit words, and a byte at 6
    R[0x885c] = p[0] << 16;  R[0x885c] |= p[1]
    R[0x8858] |= 2;  R[0x8858] = R[0x8858] & ~0x1cc | p[2];  R[0x8858] |= 1
    R[0x8848] &= ~15;  delay(200)
    R[0x8858] |= 0x20;  R[0x8848] &= ~16;  R[0x884c] = (u8)p[3];  delay(2000)
    R[0x8848] |= (u8)p[3] ? 3 : 2
0x104604 pll_96():  delay(120000);  set_pll(0x10634c)
0x10465c crystal_runs():                           // timer 0 counts the 32 kHz clock: does it?
    delay(100000);  R[0x8848] |= 0x01000000
    R[0x9800] = 0x700;  R[0x9808] = 0x3fff;  R[0x9804] = 0;  R[0x9800] |= 1
    for (n = 0xffff; n; n--) if (R[0x9804] > 32) return 1
    return 0
0x104714 usb_clock_without_crystal():
    w = V.fact2 & 0xffffff
    if (V.fact2) { a = w >> 1 & 0xffff;  b = w >> 18 } else { a = 0xfffa;  b = 22 }
    power_write(0x33, a & 0xff);  power_write(0x35, a >> 8);  power_read(0x48);  power_write(0x49, b * 2 | 1);  delay(2000)
    power_write(0x55, power_read(0x54) | 0x15)
    R[0x8848] |= 0x08000000;  R[0x885c] = 0x02ee0000;  R[0x885c] = R[0x885c];  R[0x8858] = 0x1063;  R[0x884c] = 1
    delay(100000);  R[0x8848] |= 3
```

In `0x103b90` and `0x103c08` the register numbers are those of the [PMIC](../camera/power.md), odd numbers being the write addresses of the even ones (I).

A RAM chip on `RAMSET_00` (`0x98c0`), **not this camera's**, whose PSRAM the ROM does not start ([ram.md](ram.md)):

```c
0x103d94 ram_setup(p):
    R[0x98c0] = p[0];  R[0x98c8] = p[1];  R[0x98c0] |= 0x80;  delay(4000)
    R[0x98c4] = 0x11, wait;  0x16, wait;  8 times 0x13, wait;  R[0x98cc] = p[2];  0x12, wait      // wait: until (R[0x98c4] & 0x40)
    return 0x10                                    // orders 1, 6, 3, 2: precharge, ... as an SDRAM is started (I)
0x103ea4 delay_line_on(p):
    R[0x8838] = 0;  R[0x8868] |= 0x10000000;  delay(10);  R[0x8838] |= 0x800;  delay(1000);  |= 0x80000;  delay(10)
    |= 0x3c120;  |= (u8)p[0] << 21;  delay(20);  |= 0x10;  delay(10);  |= 0x40000;  delay(100)
    for (n = p[1]; n && !(R[0x8838] & 1); n--) delay(10)
0x1040ac ram_find_delay(p):                        // 0: none of the 256 values works
    delay_line_on({0, 100000})
    for (d = 0; d < 256; d++) {
        R[0x8838] = R[0x8838] & 0xe01fffff | d << 21;  delay(2000);  ram_setup(p);  delay(2000)
        write the bytes 0..255 at ((u32 *)0x106454)[2 * (d & 15)], read back;  then the 256 bytes of 0x106354 at all 64 addresses, read back
        good: run++, and the longest run and where it ended are kept;  bad: run = 0
    }
    d = end of the longest run - its length / 2;  set d;  ram_setup(p);  return whether there was one
```

## Decompressor

```c
0x100848 lzo_decompress(from, length, to, &out_length):
    LZO1X: 0 good, -4 went past the end of the input, -8 input left over
```

Its code is LZO1X's, instruction classes and all (F, by comparison with what is published of the format; not run). Nothing in the ROM calls it or holds its address. It checks neither buffer on the way.

## Memory copy

`0x105f74 memcpy(to, from, n)`: 16 bytes at a time when both addresses are multiples of 4 and n is 16 or more, then words, then bytes; else bytes.

## Tables

| Address | What |
|---|---|
| `0x1060cc` | the three routines that ask a card whether it is ready |
| `0x1060d8` | answer to INQUIRY, 49 bytes: `BuildWin`, `Video050Loader  `, `1.00`, `.1.00 Thunder` |
| `0x10610c` | answer to REQUEST SENSE |
| `0x106120` | addresses of strings 0, 1, 2: `0x106158` (language 0409), `0x106144` (`BUILDWIN`), `0x10612c` (`BLDR v1.00`) |
| `0x10615c`, `0x10617c`, `0x10619c`, `0x1061bc` | configurations: one interface, class 8, 6, 50 (disk, SCSI, bulk only), endpoints 81 and 02; packets of 512 or 64 |
| `0x1061dc`, `0x1061de`, `0x1061e4` | the answers 0, 1 and "one disk" |
| `0x1061e6`, `0x1061f0` | qualifier; device: `1908:3319`, version 1.00 |
| `0x106214` | the seven record types of the HEX loader: `0x1031b0`, `0x1031c8`, `0x103258`, `0x10326c`, `0x103290`, `0x1032a8`, `0x1032bc` |
| `0x106230`, `0x106234` | number of sources, 9; the sources |
| `0x10634c` | PLL: `0b71`, `b000`, `0x0600`, 1: 96 MHz |
| `0x106354`, `0x106454` | test pattern and addresses for a RAM chip |
| `0x106764`, `0x106778` | end points of the two USB controllers: pairs of MUSB register and value, `ff` at the end |
| `0x106794`, `0x106854` | MUSB register numbers of the first controller; of the second, only the address of its pairs |

Register tables, for `write_table`:

| Address | For | Writes |
|---|---|---|
| `0x1062c4`–`0x106307` | serial port | `PMUX_CON0` (`0x8340`) &= ~`3ff`, \|= `0x22`; `GPIOA_FEN` (`0x8100`) &= ~`0`, \|= `3`; `GPIOA_DIR` (`0x8040`) &= ~`1`, \|= `2`; `GPIOA_PU` (`0x8080`) &= ~`0`, \|= `2`; `UART0_BAUD` (`0x9084`) = `0x340`; `UART0_CON` (`0x9080`) = `0x10` |
| `0x106554`–`0x106567` | after sampling the pins | `GPIOA_PU` = `0`; `GPIOE_PU` (`0x8090`) = `0` |
| `0x106568`–`0x10657b` | before sampling the pins | `GPIOA_PU` = `8`; `GPIOE_PU` = `0x400` |
| `0x10657c`–`0x10658b` | crystal pins | `GPIOA_PD` (`0x80c0`) &= ~`2`, \|= `0` |
| `0x10658c`–`0x1065db` | flash port closed | `CLK_CON2` (`0x8850`) &= ~`f0000000`, \|= `0`; `PMUX_CON1` (`0x8344`) &= ~`0x300000`, \|= `0`; `GPIOA_FEN` &= ~`f00`, \|= `0`; `GPIOA_PU` &= ~`0x300`, \|= `0`; `GPIOA_DIR` &= ~`0`, \|= `d00`; `SPI0_CON` (`0x9000`) = `0`; `SPI0_DMACON` (`0x900c`) = `0` |
| `0x1065dc`–`0x10663b` | flash, other pins | `CLK_CON2` &= ~`f0000000`, \|= `0x10000000`; `PMUX_CON1` &= ~`0`, \|= `0x200000`; `GPIOA_FEN` &= ~`0`, \|= `f00`; `GPIOA_PU` &= ~`0`, \|= `0x200`; `GPIOA_DIR` &= ~`d00`, \|= `0x200`; `SPI0_BAUD` (`0x924c`) = `1`; `SPI0_CON` = `0x1115205`; `SPI0_DMACON` = `0x200`; `SPI0_START` (`0x9244`) = `3ff0000` |
| `0x10663c`–`0x10669b` | flash | `CLK_CON2` &= ~`f0000000`, \|= `0x10000000`; `PMUX_CON1` &= ~`0`, \|= `0x100000`; `GPIOA_FEN` &= ~`0`, \|= `d00`; `GPIOA_PU` &= ~`0`, \|= `0x100`; `GPIOA_DIR` &= ~`c00`, \|= `0x100`; `SPI0_BAUD` = `1`; `SPI0_CON` = `0x1115005`; `SPI0_DMACON` = `0`; `SPI0_START` = `3ff0000` |
| `0x10669c`–`0x1066d7` | card port closed | `PMUX_CON1` &= ~`0x10000`, \|= `0`; `GPIOA_FEN` &= ~`c0f`, \|= `0`; `GPIOA_PU` &= ~`c0b`, \|= `0`; `GPIOA_DIR` &= ~`0`, \|= `4`; `SD_CON` (`0x9880`) = `0` |
| `0x10670c`–`0x106763` | card | `PWR_CON0` (`0x8868`) &= ~`0`, \|= `0x200000`; `PMUX_CON1` &= ~`0`, \|= `0x10000`; `GPIOA_FEN` &= ~`0`, \|= `f`; `GPIOA_PU` &= ~`0`, \|= `b`; `GPIOA_DIR` &= ~`4`, \|= `0`; `GPIOE_FEN` (`0x8110`) &= ~`0`, \|= `c00`; `GPIOE_PU` &= ~`0`, \|= `c00` |

**Sources.** [The dump](../../../dumps/README.md); [how the hidden KiB was worked out](../../../re/bootrom-hidden.md).
