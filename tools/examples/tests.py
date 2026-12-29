"""The tests of the reference's examples: tools/examples.py runs every function test_NAME here, with a Test (described there).

A test puts blocks of the pages, named "PAGE#Heading", behind the start-up of the examples, with lines of its own between them where the
page says what the example takes as given or leaves out; runs the lot in the emulator; and compares with what the page says came out.
`out N, reg` keeps a register (r.words[N]); `done` ends. The numbers expected here are the pages' own: change both together.
"""
import hashlib
import struct
import zlib

GPIO, UART, TIMER, IRQ, ADC, KEYS = ('soc/gpio.md#Example', 'soc/uart.md#Example', 'soc/timers.md#Example: a regular interrupt',
                                     'soc/interrupts.md#Example', 'soc/adc.md#Example', 'camera/keys.md#Example')


def writes(t, r, register):
    """The writes of a register, from the file --wtrace w.txt left: [(seconds, value)]."""
    out = []
    for line in r.file('w.txt').decode().splitlines():
        f = line.split()
        if len(f) >= 5 and int(f[2], 16) == register:
            out.append((float(f[0]), int(f[4], 16)))
    return out


def test_gpio(t):
    r = t.run([GPIO, '    out 0, r5\n    l.mfspr r3, r0, GPIOB\n    out 1, r3'])
    t.eq(r.words[0], 1, 'r5, the level of PB3')
    t.eq(r.words[1] & 1, 1, 'PB0 read back')
    t.quiet(r)


def test_uart(t):
    # The sending only: the emulator's UART never receives, so the example's last loop waits for ever, as its page says.
    r = t.run([UART], args=['--uart-pin'], end='')
    t.eq(r.uart, 'A', 'the text that left by PA7')
    t.check(r.logged(r'115200 baud'), 'no line of the emulator that gives 115200 baud')
    t.check(t.symbol('main') <= r.pc, 'the program is not waiting in the example')


def test_timer_interrupt(t):
    # timers.md's timer, interrupts.md's handler, and in place of the example's last line (its loop for ever) a loop of the test's
    # that counts in two registers until the handler has counted 1000.
    handler = t.block(IRQ)
    t.check(handler.rstrip().endswith('l.j     program'), 'the example of interrupts.md no longer ends with "l.j program"')
    handler = handler.rstrip().rsplit('\n', 1)[0] + '\n'
    work = '''
        l.lwz   r3, 0(r13)
        l.addi  r7, r7, 1
        l.addi  r8, r8, 1
        l.sfltui r3, 1000
        l.bf    program
        out     0, r3
        out     1, r7
        out     2, r8
        out     3, r14
    '''
    r = t.run(['    li r14, 0x12345678\n    li r13, 0x02200000\n    l.sw 0(r13), r0\n    li r7, 0\n    li r8, 0', TIMER, handler, work],
              args=['--wtrace', 'w.txt'], seconds=1.2)
    t.eq(r.words[0], 1000, 'the word the handler counts in')
    t.check(r.words[1] == r.words[2] and r.words[1] > 1000, f'the program\'s two counters: {r.words[1]} and {r.words[2]}')
    t.eq(r.words[3], 0x12345678, 'r14, which the program set before')
    acks = [s for s, v in writes(t, r, 0x98ac) if v == 0x20][1:]          # the first is the set-up's
    t.check(len(acks) >= 1000, f'{len(acks)} acknowledges by the handler')
    if len(acks) >= 1000:
        t.near(acks[999] - acks[0], 0.999, 0.0005, 'seconds from the first interrupt to the 1000th')
    t.quiet(r)


def test_interrupt_as_written(t):
    r = t.run([TIMER, IRQ], end='', seconds=5.5)
    t.check(not r.logged('watchdog'), 'the watchdog ended it')
    t.check(r.seconds and r.seconds >= 5.5 and t.symbol('handler') <= r.pc, f'not in its loop after 5.5 s (pc {r.pc:#x})')
    t.quiet(r)


def test_free_running_counter(t):
    # 10 turns of the start-up's `delay`: 24000 turns of 6 cycles each, and a few instructions more, some of them cache misses
    r = t.run(['soc/timers.md#Example: the free-running counter', '    out 0, r5'])
    t.near(r.words[0], 1440200, 200, 'r5, the count after 10 ms')
    t.quiet(r)


def test_adc_and_keys(t):
    end = '    out 0, r5\n    out 1, r6'
    for key, reading, number in ((None, 1023, 7), ('M', 705, 2), ('SHUTTER', None, 4), ('POWER', None, 6)):
        r = t.run([ADC, KEYS, end], args=['--key', f'0:{key}:1'] if key else [])
        if reading:
            t.eq(r.words[0], reading, f'the reading with {key or "no key"} held')
        t.eq(r.words[1], number, f'the key decided with {key or "no key"} held')
        t.quiet(r)


def test_clock(t):
    # Entered at 96 MHz, without the start-up's own change of clock: only its macros, and what the example takes as given.
    source = t.macros() + '''
        .section .text
        .global _start
    _start:
        l.movhi r0, 0
        l.movhi r1, 0x0240
        wr      WDT_CON, WDT_CON_FEED | 5
    ''' + t.block('soc/clocks-power.md#Example: to 144 MHz') + '''
        wr      FRC_CON, 0                  # (timers.md) the cycles of the wait
        wr      FRC_PR, 0xffffffff
        wr      FRC_CNT, 0
        wr      WDT_CON, WDT_CON_FEED | 5   # a write to find in the trace
        wr      FRC_CON, FRC_CON_RUN
        li      r4, 2400000                 # 100 ms at 144 MHz: 6 cycles a turn
    1:  l.addi  r4, r4, -1
        l.sfnei r4, 0
        l.bf    1b
        wr      WDT_CON, WDT_CON_FEED | 5
        done
    '''
    r = t.emu(t.assemble(source) + ['--entry', '2000000', '--wtrace', 'w.txt'])
    t.check(r.logged(r'^PLL1: CPU clock 144000000 Hz'), 'the clock did not go to 144 MHz')
    t.eq(t.symbol('to_144') % 32, 0, 'to_144 is not at the start of a block of 32 bytes: its address modulo 32')
    feeds = [s for s, v in writes(t, r, 0x880c)]
    t.near(feeds[2] - feeds[1], 0.100, 0.0005, 'seconds a wait of 100 ms at 144 MHz took')
    t.quiet(r)


def test_clock_gate(t):
    adc = t.block(ADC).split('\n', 1)
    t.check('CLK_GAT0_ADC' in adc[0], 'the first line of the ADC\'s example no longer opens its clock gate')
    r = t.run(['    l.mfspr r10, r0, CLK_GAT0\n    l.mfspr r11, r0, CLK_GAT1',
               'soc/clocks-power.md#Example: a clock gate',
               '    l.mfspr r5, r0, CLK_GAT0\n    out 0, r5\n    out 1, r10\n    l.mfspr r5, r0, CLK_GAT1\n    out 2, r5\n    out 3, r11',
               adc[1], '    out 4, r5'])
    t.eq(r.words[0], r.words[1] | 1 << 29, 'CLK_GAT0 afterwards: as before, with bit 29 set')
    t.eq(r.words[2], r.words[3] & ~4, 'CLK_GAT1 afterwards: as before, with bit 2 clear')
    t.check(r.logged(r'ADC is used with its clock stopped'), 'the emulator said nothing of the ADC used with its gate closed')
    t.eq(r.words[4], 0, 'the reading of the ADC with its gate closed')


def test_watchdog(t):
    lines = t.block('soc/clocks-power.md#Example: the watchdog').splitlines()
    t.check(len(lines) == 4 and lines[3].startswith('#   wr      WDT_CON, WDT_CON_RESET'), 'the example\'s four lines are no longer what the test knows')
    stay = '    l.j     .\n'
    r = t.run(lines[:3], end=stay, seconds=31)
    t.check(not r.logged('watchdog') and r.seconds >= 31, 'stopped, the watchdog still ended the program within 31 s')
    r = t.run(lines[:1], end=stay, seconds=3, args=['--wtrace', 'w.txt'])
    fed = writes(t, r, 0x880c)[-1][0]
    t.near((r.time_of('watchdog expired') or 0) - fed, 1.797, 0.01, 'seconds from the feed to the end')
    r = t.run([lines[3][1:]], end=stay, seconds=3)
    t.check(r.logged('immediate reset') and r.seconds < 0.1, 'WDT_CON_RESET did not end the program at once')


def fill(t, text, mark, lines):
    """Puts lines in place of the one line of a block that starts with `mark` (a place the block leaves to another example)."""
    parts = text.split('\n')
    at = [i for i, l in enumerate(parts) if l.strip().startswith(mark)]
    t.check(len(at) == 1, f'{len(at)} lines start with "{mark}", not one')
    if at:
        parts[at[0]:at[0] + 1] = lines.rstrip('\n').split('\n')
    return '\n'.join(parts)


STAY = '    wr      WDT_CON, WDT_CON_STOP\n    l.j     .\n'      # an end that writes nothing back from the data cache
CACHE = 'soc/cpu.md#Example'


def test_caches(t):
    # 2500 words stored through the data cache from 8 past a line's start; what the RAM itself holds afterwards.
    store = '''
        li      r5, 0x02280008
        li      r6, 10000
        li      r7, 0xa5a5a5a5
    1:  l.sw    0(r5), r7
        l.addi  r5, r5, 4
        l.addi  r6, r6, -4
        l.sfnei r6, 0
        l.bf    1b
        li      r5, 0x02280008
        li      r6, 10000
    '''
    example = t.block(CACHE)
    switch_on, blank, loop = example.partition('\n\n')
    t.check(blank and 'DCACHE_WBADR' in loop and 'DCACHE_WBADR' not in switch_on, 'the example is no longer the switching on, a blank line, the loop')
    other = loop.replace('l.mtspr r0, r5, DCACHE_WBADR', 'l.mtspr r0, r5, DCACHE_WBINVADR')
    t.check(other != loop, 'the line that writes DCACHE_WBADR is no longer what the test knows')
    for what, parts, expected in (('the example', [switch_on, store, loop], 2500),
                                  ('the example without its loop', [switch_on, store], 2500 - 2046),
                                  ('the example with DCACHE_WBINVADR',
                                   [switch_on, store, other], 2500)):
        r = t.run(parts, args=['--ram-zero', '--dump', '2280000:2800:ram.bin'], end=STAY)
        ram = r.file('ram.bin')
        t.eq(sum(ram[i:i + 4] == b'\xa5' * 4 for i in range(8, 10008, 4)), expected, f'{what}: words of the 2500 that are in the RAM')
        t.eq(ram[:8] + ram[10008:10016], bytes(16), f'{what}: the bytes before and behind the range')
        t.quiet(r)


def test_dma_copy(t):
    store = '''
        li      r5, 0x02100000
        li      r6, 4096
        li      r7, 0x11223344
    1:  l.sw    0(r5), r7
        l.addi  r7, r7, 1
        l.addi  r5, r5, 4
        l.addi  r6, r6, -4
        l.sfnei r6, 0
        l.bf    1b
    '''
    compare = '''
        li      r5, 0x02200000
        li      r6, 4096
        li      r7, 0x11223344
        li      r8, 0
    1:  l.lwz   r3, 0(r5)
        l.sfeq  r3, r7
        l.bf    2f
        l.addi  r8, r8, 1
    2:  l.addi  r7, r7, 1
        l.addi  r5, r5, 4
        l.addi  r6, r6, -4
        l.sfnei r6, 0
        l.bf    1b
        out     0, r8
    '''
    example = t.block('soc/copy.md#Example: a DMA copy')
    # the RAM itself filled with zeros first, written back: on the camera it still holds the words
    # of an earlier run
    clear = store.replace('    1:  l.sw    0(r5), r7\n', '    1:  l.sw    0(r5), r0\n') + '''
        wr      DCACHE_LEN, 255
        wr      DCACHE_WBADR, 0x02100000
    '''
    r = t.run([clear, store, example, compare])
    t.eq(r.words[0], 0, 'words of the 1024 that the CPU reads wrong at the destination')
    t.quiet(r)
    lines = example.split('\n')
    t.check('DCACHE_WBADR, 0x02100000' in lines[1], 'the example\'s first two lines no longer write the source back')
    r = t.run([clear, store, '\n'.join(lines[2:]), compare])
    t.eq(r.words[0], 1024, 'without the first two lines: words of the 1024 that the CPU reads wrong at the destination')


def test_rotation(t):
    # A picture whose every byte differs from its neighbours'; the source and the result go to and from the RAM itself.
    w, h = 320, 240
    luma = bytes((x * 7 + y * 13) & 0xff for y in range(h) for x in range(w))
    chroma = bytes((x * 5 + y * 11 + 3) & 0xff for y in range(h // 2) for x in range(w))
    t.write('source.bin', luma + chroma)
    r = t.run(['soc/copy.md#Example: a picture turned'], args=['--ram', '2100000:source.bin', '--dump', '2200000:1e000:result.bin'])
    result = r.file('result.bin')
    # a quarter to the left: line j of the result is column 319 - j of the source, read downwards; 256 bytes a line
    bad = sum(result[j * 256 + i] != luma[i * w + (w - 1 - j)] for j in range(w) for i in range(h))
    t.eq(bad, 0, 'bytes of brightness that are not the source\'s, turned a quarter to the left')
    base = 256 * 320        # colour: 160 lines of 120 pairs
    bad = sum(result[base + j * 256 + 2 * i + k] != chroma[i * w + 2 * (w // 2 - 1 - j) + k]
              for j in range(w // 2) for i in range(h // 2) for k in (0, 1))
    t.eq(bad, 0, 'bytes of colour that are not the source\'s, turned a quarter to the left')
    t.quiet(r)


def test_rle(t):
    t.write('source.bin', b'\xf9' * 1024)
    r = t.run(['soc/copy.md#Example', '    out 0, r5\n    out 1, r6'], args=['--ram-zero', '--ram', '2100000:source.bin', '--dump', '2200000:8:result.bin'])
    t.eq(r.file('result.bin'), bytes.fromhex('ff03f9ff00000000'), 'the bytes at the destination')
    t.eq(r.words[1], 1, 'r6, the words written')
    t.eq(r.words[0], 1, 'r5, the bits of RLE_PND')
    t.quiet(r)


FLASH = 'soc/spi-flash.md#Example'


def test_flash_identity(t):
    r = t.run([FLASH, '    out 0, r5'])
    t.eq(r.words[0], 0x5e4015, 'r5, the identity')
    t.quiet(r)


def test_flash_read(t):
    words = ''.join(f'    l.lwz r3, {4 * i}(r7)\n    out {i}, r3\n' for i in range(4))
    r = t.run([FLASH, 'camera/flash.md#Example', '    li r7, 0x02100000\n' + words])
    image = (t.ROOT / 'dumps/stock-flash.bin').read_bytes()[:16]
    t.eq(struct.pack('<4I', *r.words[:4]), image, 'the 16 bytes read')
    t.eq(image[4:8], b'BLDR', 'the image\'s bytes 4 to 7')
    t.quiet(r)


PMIC = 'camera/power.md#Example: a register read and written'


def pmic_routines(t):
    """The routines of the PMIC's example without its own first lines, for an example that takes only them as given."""
    text = t.block(PMIC)
    start, end = text.find('pmic_read:'), text.find('pmic_end:')
    t.check(0 < start < end, 'the PMIC\'s example no longer has pmic_read: ... pmic_end:')
    return text[start:end]


def test_pmic(t):
    r = t.run([PMIC, '    l.addi r5, r0, 0x54\n    l.jal pmic_read\n    out 0, r6'], args=['--wtrace', 'w.txt'])
    sent = [v for s, v in writes(t, r, 0x88ec)]
    t.eq(sent[:4], [0x54, 0, 0x55, 0x61], 'the bytes sent to the PMIC: read 0x54, write 0x54 with 0x21 | 0x40')
    t.eq(r.words[0], 0x61, 'register 0x54 read again')
    t.check(r.logged(r'^backlight ON'), 'the emulator did not say that the backlight came on')


def test_turning_off(t):
    r = t.run([PMIC, 'camera/power.md#Example: turning off'], args=['--wtrace', 'w.txt'], end='')
    sent = [v for s, v in writes(t, r, 0x88ec)][4:]          # after the four bytes of the PMIC's own example
    t.eq(sent, [0x54, 0, 0x55, 0x01, 0x45, 0x10, 0x43, 0xe0, 0x41, 0x02], 'the bytes sent to the PMIC')
    t.check(r.logged(r'^PMIC 0x40 = 02: main power domain released') and r.seconds < 0.1, 'the camera did not go off')


I2C, SENSOR, CAPTURE = 'soc/i2c.md#Example', 'camera/sensors.md#Example', 'soc/capture.md#Example'


def test_i2c(t):
    r = t.run([I2C, '    out 0, r5'], args=['--sensors'])
    t.eq(r.words[0], 0x39, 'r5, the sensor\'s ID')
    t.quiet(r)


def sensor_parts(t):
    """The sensors' example with what it takes as given put where it says: the I2C's example whole, which sets the bus up, reads the ID
    (to r5, kept in r15) and brings the routines; and the page's table in place of the four words that stand for it."""
    pairs = ' '.join(t.text('camera/sensors.md#The register table')).split()
    t.eq(len(pairs), 2 * 349, 'numbers in the register table')
    table = ''.join(f'    .word   0x{a}{b}\n' for a, b in zip(pairs[::2], pairs[1::2]))
    text = fill(t, t.block(SENSOR), '#   here: the set-up of the I2C', t.block(I2C) + '    l.or    r15, r5, r0\n')
    return [fill(t, text, '.word   0xfd00, 0x1d25, 0x3107, 0x3201', table), '    out 0, r15\n']


def test_sensor_and_capture(t):
    scene = bytes((x * 3 + y * 5) % 251 for y in range(480) for x in range(640))
    t.write('scene.pgm', b'P5\n640 480\n255\n' + scene)
    r = t.run(sensor_parts(t) + [CAPTURE], seconds=1.5,
              args=['--sensors', '--sensor-log', 'sensor.txt', '--dvp', '--scene', 'scene.pgm', '--dump', '2100000:1c200:picture.bin'])
    t.eq(r.words[0], 0x39, 'the ID read')
    got = [l.split()[2:] for l in r.file('sensor.txt').decode().splitlines()]
    pairs = ' '.join(t.text('camera/sensors.md#The register table')).split()
    t.eq(got, [['fd', '00']] + [list(p) for p in zip(pairs[::2], pairs[1::2])] + [['31', '07']],
         'what the sensor was sent: the I2C example\'s write, the 349 pairs, the orientation')
    picture = r.file('picture.bin')
    # the emulator's model: each byte of brightness the mean of the four of the scene it covers; no colour in a grey scene
    def mean(x, y):
        return (scene[2 * y * 640 + 2 * x] + scene[2 * y * 640 + 2 * x + 1] + scene[(2 * y + 1) * 640 + 2 * x]
                + scene[(2 * y + 1) * 640 + 2 * x + 1] + 2) // 4
    t.eq(sum(picture[y * 320 + x] != mean(x, y) for y in range(240) for x in range(320)), 0,
         'bytes of brightness at 0x02100000 that are not the scene at 320 x 240')
    t.eq(picture[320 * 240:], b'\x80' * (320 * 120), 'the colour behind it')
    t.quiet(r)


def boot_image(t, name, code, load, entry=None):
    """A flash image the BootROM starts: the least header of soc/boot.md, "The header", and the program in the sectors behind it."""
    sectors = -(-len(code) // 512)
    header = bytearray(512)
    header[0x000:0x00c] = bytes.fromhex('0000 0200') + b'BLDR' + bytes.fromhex('00 01 04 00')      # flags 0x04: no sum
    header[0x020:0x030] = struct.pack('<4I', load, 1, sectors, load if entry is None else entry)
    header[0x038:0x040] = bytes.fromhex('00 08 00 00 0f c0 13 03')                                   # by DMA; the read command, 03
    header[0x040:0x044] = struct.pack('<I', 5)
    header[0x1fe:0x200] = b'\x55\xaa'
    image = bytes(header) + code
    return t.write(name, image + b'\xff' * ((2 << 20) - len(image)))          # the emulator's flash: 2 MiB


def from_flash(t, source, load, seconds, args=()):
    """Assembles a source for on-chip RAM, puts it in a flash image and switches the camera on: the BootROM loads and enters it."""
    t.assemble(source, at=load)
    image = boot_image(t, 'flash.img', t.folder.joinpath('p-code.bin').read_bytes(), load)
    return t.emu(['--flash', t.folder / image] + list(args), seconds, out=False)


def test_psram(t):
    source = t.macros() + '''
        .section .text
        .global _start
    _start:
        l.movhi r0, 0
    ''' + t.block('soc/ram.md#Example') + '''
    psram_runs:                             # the PSRAM keeps what is stored: 1024 words written, read again, the wrong ones counted
        li      r5, 0x02000000
        li      r6, 0x1357abcd
        l.addi  r7, r0, 1024
    1:  l.sw    0(r5), r6
        l.add   r6, r6, r6
        l.addi  r6, r6, 3
        l.addi  r5, r5, 4
        l.addi  r7, r7, -1
        l.sfnei r7, 0
        l.bf    1b
        li      r5, 0x02000000
        li      r6, 0x1357abcd
        l.addi  r7, r0, 1024
        l.addi  r8, r0, 0
    2:  l.lwz   r3, 0(r5)
        l.sfeq  r3, r6
        l.bf    3f
        l.addi  r8, r8, 1
    3:  l.add   r6, r6, r6
        l.addi  r6, r6, 3
        l.addi  r5, r5, 4
        l.addi  r7, r7, -1
        l.sfnei r7, 0
        l.bf    2b
        l.addi  r3, r0, 0x600d
        l.sw    0x3000(r0), r3
        l.sw    0x3004(r0), r8
        l.j     .
    psram_not_this_chip:
        l.addi  r3, r0, 0x0bad
        l.sw    0x3000(r0), r3
        l.j     .
    '''
    r = from_flash(t, source, 0x1000, 3, ['--dump', '3000:8:end.bin'])
    t.eq(struct.unpack('<2I', r.file('end.bin')), (0x600d, 0), 'where it ended (600d: psram_runs) and the words the PSRAM did not keep')
    t.check(r.logged(r'^the PSRAM is started'), 'the emulator did not say that the PSRAM was started')
    # what the page says the log has: the table's registers only stored, and the supplies not secured, which is not this example's work
    t.quiet(r, but=(r'^BootROM: start-up source 5, the flash$', r'unmodelled SPR PSRAM_\w+ \(f8[0-9a-f]{2}\)',
                    r'^the PSRAM is started', r'^one second after power-on the PMIC was not told to keep the camera on'))


def test_turning_on(t):
    source = t.macros() + '''
        .section .text
        .global _start
    _start:
        l.movhi r0, 0
        l.addi  r1, r0, 0x4000              # a stack in on-chip RAM
        l.j     main
    delay:                                  # the start-up's routine: r3 milliseconds, counted for 144 MHz
        l.sfeqi r3, 0
        l.bf    2f
        l.addi  r4, r0, 24000
    1:  l.addi  r4, r4, -1
        l.sfnei r4, 0
        l.bf    1b
        l.addi  r3, r3, -1
        l.j     delay
    2:  l.jr    r9
    ''' + pmic_routines(t) + 'main:\n' + t.block('camera/power.md#Example: turning on') + '''
        l.addi  r10, r0, 0x40               # the PMIC's registers 0x40, 0x42 ... 0x5a to on-chip 0x3000, then r7
        li      r11, 0x3000
    9:  l.or    r5, r10, r0
        l.jal   pmic_read
        l.sw    0(r11), r6
        l.addi  r11, r11, 4
        l.addi  r10, r10, 2
        l.sfnei r10, 0x5c
        l.bf    9b
        l.sw    0(r11), r7
    8:  wr      WDT_CON, WDT_CON_FEED | 5
        l.j     8b
    '''
    r = from_flash(t, source, 0x1000, 2.5, ['--dump', '3000:3c:end.bin'])
    got = struct.unpack('<15I', r.file('end.bin'))
    for number, value in ((0x40, 0x16), (0x42, 0x50), (0x44, 0x00), (0x54, 0x21), (0x58, 0x0c),
                          (0x5a, 0x08)):
        t.eq(got[(number - 0x40) // 2], value, f'the PMIC\'s register {number:#x}')
    t.eq(got[14] & 2, 0, 'bit 1 of r7: started by the alarm')
    t.quiet(r, but=(r'^BootROM: start-up source 5, the flash$',))          # and so nothing about the supplies after a second


def test_back_to_the_loader(t):
    r = t.run(['soc/boot.md#Example'], end='', seconds=1)
    t.eq(r.log, ['PLL1: CPU clock 144000000 Hz', 'PLL1: CPU clock 96000000 Hz', 'BootROM loader entered, stack 00004f6c'],
         'what the emulator said: the start-up\'s clock, the example\'s, the entry with the stack')
    t.eq(r.pc, 0x10385c, 'where the CPU came to')


def test_usb(t):
    look = '''
        li      r5, 0
    1:  l.mfspr r3, r0, USB0_INTRUSB        # until the bus is reset: bit 2
        l.or    r5, r5, r3
        l.andi  r3, r3, 4
        l.sfeqi r3, 0
        l.bf    1b
        out     0, r5
    2:  l.mfspr r3, r0, USB0_INTRUSB        # "read USB0_INTRUSB, USB0_INTRTX ... again and again":
        l.mfspr r3, r0, USB0_INTRTX         # until endpoint 0 has something: bit 0
        l.andi  r3, r3, 1
        l.sfeqi r3, 0
        l.bf    2b
        out     1, r3
        l.mfspr r3, r0, USB0_RXCOUNT
        out     2, r3
        li      r5, 0x8000
        l.lwz   r3, 0(r5)
        out     3, r3
        l.lwz   r3, 4(r5)
        out     4, r3
        l.mfspr r3, r0, USB0_TXCSRL         # CSR0, with endpoint 0
        out     5, r3
        out     6, r10
    '''
    count = '    l.addi  r10, r10, 1                 # the looks at USB1_04\n'
    example = fill(t, t.block('soc/usb.md#Example'), '1:  wait    1', count + '1:  wait    1')
    r = t.run(['    l.addi  r10, r0, 0', example, look], args=['--usb', 'host'], seconds=1)
    t.eq(r.words[0] & 4, 4, 'bit 2 of USB0_INTRUSB: the bus reset')
    t.eq(r.words[1], 1, 'bit 0 of USB0_INTRTX')
    t.eq(r.words[2], 8, 'USB0_RXCOUNT')
    t.eq(struct.pack('<2I', *r.words[3:5]), bytes.fromhex('8006000100001200'), 'the bytes at 0x8000')
    t.eq(r.words[5] & 1, 1, 'bit 0 of CSR0')
    t.eq(r.words[6], 1, 'looks at USB1_04 before its bit 3 came')
    t.quiet(r, but=(r'^usb host: connected, bus reset$',))


def test_sd(t):
    card = bytes((i * 7 + (i >> 9) * 31 + 5) & 0xff for i in range(1 << 20))
    t.write('card.img', card)
    r = t.run(['soc/sd.md#Example'], args=['--sd', 'card.img', '--dump', '2100000:200:sector.bin', '--wtrace', 'w.txt'])
    t.eq(r.file('sector.bin'), card[:512], 'the 512 bytes at 0x02100000')
    t.eq([v & 0x3f for s, v in writes(t, r, 0x9898)], [0, 8, 55, 41, 2, 3, 9, 7, 16, 17], 'the commands sent')
    t.quiet(r)


# The tables of the JPEG standard's annex K: two quantizers (in zigzag order), and for each Huffman table the number of codes of each
# length, 1 to 16 bits, then the symbols in the order of their codes.
QUANTIZERS = (
    '100b0c0e0c0a100e0d0e1211101318281a181616183123251d283a333d3c3933383740485c4e404457453738506d51575f626768673e4d71797064785c656763',
    '1112121815182f1a1a2f634238426363636363636363636363636363636363636363636363636363636363636363636363636363636363636363636363636363')
HUFFMAN = {        # DC 0, DC 1, AC 0, AC 1
    'dc0': ('00010501010101010100000000000000', '000102030405060708090a0b'),
    'dc1': ('00030101010101010101010000000000', '000102030405060708090a0b'),
    'ac0': ('0002010303020403050504040000017d',
            '01020300041105122131410613516107227114328191a1082342b1c11552d1f02433627282090a161718191a25262728292a3435363738393a43444546474849'
            '4a535455565758595a636465666768696a737475767778797a838485868788898a92939495969798999aa2a3a4a5a6a7a8a9aab2b3b4b5b6b7b8b9bac2c3c4c5'
            'c6c7c8c9cad2d3d4d5d6d7d8d9dae1e2e3e4e5e6e7e8e9eaf1f2f3f4f5f6f7f8f9fa'),
    'ac1': ('00020102040403040705040400010277',
            '000102031104052131061241510761711322328108144291a1b1c109233352f0156272d10a162434e125f11718191a262728292a35363738393a434445464748'
            '494a535455565758595a636465666768696a737475767778797a82838485868788898a92939495969798999aa2a3a4a5a6a7a8a9aab2b3b4b5b6b7b8b9bac2c3'
            'c4c5c6c7c8c9cad2d3d4d5d6d7d8d9dae2e3e4e5e6e7e8e9eaf2f3f4f5f6f7f8f9fa'),
}


def jpeg_tables():
    """The encoder's table memory, 0x66000 to 0x66fff, as soc/jpeg.md, "Encode", lays it out."""
    m = bytearray(0x1000)
    m[0:128] = bytes.fromhex(QUANTIZERS[0] + QUANTIZERS[1])
    for i, (name, symbols_at, codes_at) in enumerate((('dc0', 192, 0xc00), ('dc1', 220, 0xc20), ('ac0', 248, 0x800), ('ac1', 426, 0xa00))):
        counts, symbols = (bytes.fromhex(x) for x in HUFFMAN[name])
        m[128 + 16 * i:144 + 16 * i] = counts
        m[symbols_at:symbols_at + len(symbols)] = symbols
        code, k = 0, 0
        for length in range(1, 17):                  # the codes of a Huffman table, as the standard counts them
            for _ in range(counts[length - 1]):
                entry = (length - 1) << 12 | (code & 0xfff)
                m[codes_at + 2 * symbols[k]:codes_at + 2 * symbols[k] + 2] = struct.pack('<H', entry)
                code, k = code + 1, k + 1
            code <<= 1
    return bytes(m)


def test_jpeg(t):
    import io
    from PIL import Image                # the "ordinary JPEG reader"
    w, h = 320, 240
    luma = bytes(128 + int(100 * ((x // 40 + y // 40) % 2 - 0.5) * (x / w)) for y in range(h) for x in range(w))       # a board, stronger to the right
    t.write('picture.bin', luma + b'\x80' * (w * h // 2))
    t.write('tables.bin', jpeg_tables())
    r = t.run(['soc/jpeg.md#Example', '    out 0, r5\n    out 1, r6'],
              args=['--ram', '66000:tables.bin', '--ram', '2100000:picture.bin', '--dump', '2200000:10000:file.bin'])
    t.eq(r.words[0] & 0x40, 0x40, 'bit 6 of JPEG0_FLG, in r5')
    end = r.words[1] - 0x02200000
    data = r.file('file.bin')
    t.check(0 < end <= 0x10000 and end % 8 == 0, f'r6, the file\'s end: {r.words[1]:#x}')
    mark = data.rfind(b'\xff\xd9', 0, end)
    t.check(data[:2] == b'\xff\xd8' and end - 9 <= mark, 'the file does not begin with ff d8 or does not end with ff d9 within 7 bytes of r6')
    picture = Image.open(io.BytesIO(data[:mark + 2]))
    t.eq(picture.size, (w, h), 'the size of the picture in the file')
    got = picture.convert('L').tobytes()
    worst = max(abs(a - b) for a, b in zip(got, luma))
    t.check(worst <= 24, f'the picture in the file is not the one given: a pixel differs by {worst}')
    t.quiet(r)


SOUND = 'soc/audio.md#Example: the start'


def test_sound_played(t):
    import math
    import wave
    samples = struct.pack('<16000h', *(int(12000 * math.sin(2 * math.pi * 500 * i / 16000)) for i in range(16000)))
    t.write('samples.bin', samples)
    r = t.run([SOUND, 'soc/audio.md#Example: a block played'], seconds=1.5,
              args=['--ram', '2100000:samples.bin', '--wav', 'out.wav', '--wtrace', 'w.txt'])
    with wave.open(str(t.folder / 'out.wav')) as f:
        t.eq((f.getframerate(), f.getnchannels(), f.getsampwidth()), (16000, 1, 2), 'the file\'s rate, channels and bytes a sample')
        sound = f.readframes(f.getnframes())
    at = sound.find(samples)
    t.check(0 <= at <= 64 and not any(sound[:at]) and not any(sound[at + len(samples):]),
            'the sound written is not the 16000 samples stored, with silence around them')
    start = [s for s, v in writes(t, r, 0x914c) if v == 8]
    off = [s for s, v in writes(t, r, 0x8874)]
    # the example sees the end at a look every millisecond, waits one more, and turns the amplifier off
    t.check(len(start) == 1 and 1.000 <= off[-1] - start[0] - 0.001 <= 1.0015, f'seconds from the start to bit 2 of SPK_STA: {off[-1] - start[0] - 0.001:.4f}')
    t.quiet(r, but=(r'^sound: plays at 16000 samples a second',))


def test_sound_recorded(t):
    r = t.run([SOUND, 'soc/audio.md#Example: a block recorded'], seconds=0.6,
              args=['--ram-zero', '--dump', '2100000:2020:block.bin', '--wtrace', 'w.txt'])
    block = r.file('block.bin')
    wave = struct.unpack('<4096h', block[:8192])
    # the emulator's microphone: a triangle of 500 Hz between -8000 and 8000, so steps of 1000 at 16000 samples a second
    t.check(max(wave) == 8000 and min(wave) == -8000 and all(abs(a - b) == 1000 for a, b in zip(wave, wave[1:])),
            'the block does not hold the emulator\'s wave, a triangle of 500 Hz')
    t.eq(block[8192:], bytes(32), 'the bytes behind the block')
    started = [s for s, v in writes(t, r, 0x9100) if v & 1]
    full = [s for s, v in writes(t, r, 0x9114) if v == 0x30100]
    t.check(len(started) == 1 and len(full) == 1 and 0.256 <= full[0] - started[0] <= 0.2575, 'the block was not full 0.256 s after the start')
    t.quiet(r, but=(r'^microphone: capture at 16000 Hz$',))


def test_printer(t):
    def job(*args):
        r = t.run(['camera/printer.md#Example'], seconds=3, end='    wr      WDT_CON, WDT_CON_STOP\n    l.j     .\n',
                  args=['--head-log', 'head.txt', '--paper', 'strip.png'] + list(args))
        return r, [l.split() for l in r.file('head.txt').decode().splitlines()]
    r, head = job('--paper-sensor', 'present', '--adc1', '812')
    strobes, steps, supply = ([l for l in head if l[0] == k] for k in 'SMP')
    t.eq(len(strobes), 2048, 'pulses on PA9')
    t.check(all(99.5 <= float(l[2]) <= 100.6 and l[3] == '1' for l in strobes), 'a pulse on PA9 did not last 100 us with PB6 high')
    rows = []
    for k in range(0, len(strobes) - 63, 64):          # a line: two half-lines of 32 passes; its dots are all those heated in it
        dots = 0
        for l in strobes[k:k + 64]:
            dots |= int(l[5], 16)
        rows.append(f'{dots:096x}')
    t.eq(rows, ['ffff0000' * 12] * 16 + ['0000ffff' * 12] * 16, 'the 32 lines of dots: two rows of squares of 16')
    if len(strobes) == 2048:
        t.near((float(strobes[-64][1]) - float(strobes[0][1])) / 31, 0.0143, 0.0001, 'seconds a line')
        t.eq(len([m for m in steps if float(m[1]) > float(strobes[-1][1])]), 80 * 4 + 1, 'the motor\'s steps after the last line: the feed, then off')
    t.check(len(supply) == 2 and supply[0][2] == '1' and supply[1][2] == '0', 'PB6 did not go high once and low once')
    t.near(float(supply[-1][1]) - float(supply[0][1]), 1.53, 0.005, 'seconds PB6 was high')
    t.check(not [l for l in head if l[0] == 'X'], 'the head\'s model complained (X lines of the head log)')
    t.quiet(r)
    for what, args in (('no paper', ('--paper-sensor', 'none', '--adc1', '812')), ('a reading of 400', ('--paper-sensor', 'present', '--adc1', '400'))):
        r, head = job(*args)
        t.check([l[0] for l in head] == ['P', 'P'] and float(head[1][1]) - float(head[0][1]) <= 0.00105,
                f'with {what}: PB6 was not low again after 1 ms with no pulse and no step')
        t.quiet(r)
    r, head = job('--paper-sensor', 'out:0.2', '--adc1', '812')
    strobes = [l for l in head if l[0] == 'S']
    t.check(strobes and len(strobes) % 32 == 0 and 0.2 <= float(strobes[-1][1]) <= 0.2 + 0.0069 and float(head[-1][1]) <= 0.2 + 0.007
            and head[-1][:3:2] == ['P', '0'], 'with the paper running out after 0.2 s the job did not end at the next half-line')
    t.check(not [l for l in head if l[0] == 'X'], 'the head\'s model complained when the paper ran out')
    t.quiet(r)


SCREEN = 'camera/screen.md#The program'


def bars(t, name):
    """The colours of a screenshot at the middle of each of eight upright bars, as letters; and the picture."""
    from PIL import Image
    picture = Image.open(t.folder / name).convert('RGB')
    t.eq(picture.size, (320, 240), 'the size of the screenshot')
    names = {(1, 1, 1): 'white', (1, 1, 0): 'yellow', (0, 1, 1): 'cyan', (0, 1, 0): 'green', (1, 0, 1): 'magenta', (1, 0, 0): 'red',
             (0, 0, 1): 'blue', (0, 0, 0): 'black'}
    def colour(x, y):
        p = picture.getpixel((x, y))
        return names[tuple(int(c > 128) for c in p)] if all(c < 40 or c > 215 for c in p) else str(p)
    return colour, picture


BARS = ['white', 'yellow', 'cyan', 'green', 'magenta', 'red', 'blue', 'black']


def test_screen(t):
    run = ['--entry', '2000000', '--panel-reset', '--shot', '1:screen.png', '--wtrace', 'w.txt']
    r = t.emu(t.program(SCREEN) + run, seconds=1.1, out=False)
    colour, _ = bars(t, 'screen.png')
    for y in (30, 120, 230):
        t.eq([colour(40 * i + 20, y) for i in range(8)], BARS, f'the eight bars at line {y}')
    t.eq([colour(x, y) for x, y in ((2, 2), (17, 17), (22, 10), (10, 22))], ['black', 'black', 'white', 'white'],
         'the black square of 20 x 20 at the top left: two points in it, two beside it')
    t.near(r.time_of('backlight ON'), 0.43, 0.01, 'seconds from the entry to the backlight, the picture being there')
    line = [(s, v >> 10 & 1) for s, v in writes(t, r, 0x886c)]              # the reset line: bit 10 of PWR_CON1
    edges = [(s, b) for (s, b), (_, before) in zip(line[1:], line) if b != before]
    t.check(len(edges) >= 3 and [b for _, b in edges[-3:]] == [1, 0, 1], f'the reset line did not go high, low, high: {edges}')
    if len(edges) >= 3:
        t.near(edges[-2][0] - edges[-3][0], 0.050, 0.0005, 'seconds the reset line was high')
        t.near(edges[-1][0] - edges[-2][0], 0.100, 0.0005, 'seconds the reset line was low')
    t.quiet(r, but=(r'^backlight ON',))

    def without_wake(source):
        line = '    .byte 0, 20, 0x11'
        t.check(source.count(line) == 1, 'the table\'s line of the command 0x11 is no longer what the test knows')
        return source.replace(line, '#' + line)
    r = t.emu(t.program(SCREEN, without_wake) + run, seconds=1.1, out=False)
    colour, _ = bars(t, 'screen.png')
    t.eq({colour(x, y) for x in range(4, 320, 8) for y in range(4, 240, 8)}, {'black'}, 'the screen without the command 0x11')
    t.check(r.logged(r'the panel is asleep \(no command 11 since its reset\)'), 'the emulator did not say that the panel is asleep')


def test_next_frame(t):
    # Put before the program's last loop, after a black band is drawn into the picture's two planes (the data cache is off there).
    band = '''
        li      r5, LUMA + 100 * 320
        li      r6, 40 * 320
        l.addi  r3, r0, 16
    band:
        l.sb    0(r5), r3
        l.addi  r5, r5, 1
        l.addi  r6, r6, -1
        l.sfnei r6, 0
        l.bf    band
        li      r5, CHROMA + 50 * 320
        li      r6, 20 * 320
        l.addi  r3, r0, 128
    band_colour:
        l.sb    0(r5), r3
        l.addi  r5, r5, 1
        l.addi  r6, r6, -1
        l.sfnei r6, 0
        l.bf    band_colour
    '''
    example = t.block('soc/display.md#Example: the next frame, at the TE event')

    def edit(source):
        t.check(source.count('\nforever:') == 1, 'the program no longer has its last loop, forever:')
        return source.replace('\nforever:', band + example + '\nforever:')
    r = t.emu(t.program(SCREEN, edit) + ['--entry', '2000000', '--panel-reset', '--shot', '1:screen.png', '--wtrace', 'w.txt'], seconds=1.1, out=False)
    colour, _ = bars(t, 'screen.png')
    t.eq([colour(40 * i + 20, 50) for i in range(8)], BARS, 'the eight bars at line 50')
    t.eq({colour(x, y) for x in range(4, 320, 8) for y in (100, 120, 139)}, {'black'}, 'the band, lines 100 to 139')
    t.eq([colour(40 * i + 20, 150) for i in range(8)], BARS, 'the eight bars at line 150')
    cleared = [s for s, v in writes(t, r, 0xa804) if v == 0x00901000]
    sent = [s for s, v in writes(t, r, 0xa800) if v == 0x33]
    t.check(len(cleared) == 1 and len(sent) == 1, 'the example did not clear event 4 once and send one frame at it')
    if len(cleared) == 1 and len(sent) == 1:          # the emulator's TE events are 19.04 ms apart; the first wait is a part of that
        t.check(0.0002 < sent[0] - cleared[0] <= 0.01905, f'the wait for the TE event lasted {sent[0] - cleared[0]:.4f} s, not a part of a period')
    t.quiet(r, but=(r'^backlight ON',))


FIRST = 'soc/programs.md#A first program'


def test_first_program(t):
    r = t.emu(t.program(FIRST) + ['--entry', '2000000', '--uart-pin'], seconds=3, out=False)
    t.eq([text for _, text in r.uart_lines], ['hello from the camera'] * len(r.uart_lines), 'the lines sent')
    times = [float(s) for s, _ in r.uart_lines]
    t.check(len(times) >= 5 and all(abs(b - a - 0.52) < 0.01 for a, b in zip(times, times[1:])), f'the lines did not come every 0.52 s: {times}')
    t.check(r.logged(r'^UART: 115200 baud'), 'the emulator did not give 115200 baud')
    t.quiet(r, but=(r'^UART: 115200 baud',))

    def unfed(source):
        line = '    l.jal   feed                  # well within the watchdog\'s 1.8 s\n'
        t.check(source.count(line) == 1, 'the loop\'s line that feeds the watchdog is no longer what the test knows')
        return source.replace(line, '')
    r = t.emu(t.program(FIRST, unfed) + ['--entry', '2000000', '--uart-pin'], seconds=3, out=False)
    t.near(r.time_of('watchdog expired'), 1.797, 0.01, 'seconds until the watchdog ended the program that does not feed it')


def test_code_before_the_load(t):
    # A flash, or a partition of a card, as soc/boot.md describes it: the header with the page's code at 0x4c; behind it the piece of
    # 16 sectors for on-chip RAM, whose routine at 0x1238 is the example of soc/ram.md; then a program for the PSRAM.
    t.assemble('    .global _start\n_start:\n' + t.block('soc/boot.md#Code before the load'), 'code', at=0x4a4c)      # the label for the linker
    code = t.folder.joinpath('code-code.bin').read_bytes()
    t.check(len(code) <= 0x1fe - 0x4c, f'the code has {len(code)} bytes: more than fit before 55 aa')
    piece = t.macros() + '''
        .section .text
        .global _start
    _start:
        .org    0x1238
        l.sw    0x3008(r0), r1              # what the routine is called with: the stack, the return
        l.sw    0x300c(r0), r9
    ''' + t.block('soc/ram.md#Example') + '''
    psram_runs:
        l.addi  r3, r0, 0x600d
        l.sw    0x3000(r0), r3
        l.jr    r9
    psram_not_this_chip:
        l.j     .
    '''
    t.assemble(piece, 'piece', at=0)
    piece = t.folder.joinpath('piece-code.bin').read_bytes()
    t.check(len(piece) <= 16 * 512, f'the piece has {len(piece)} bytes: more than 16 sectors')
    program = t.macros() + '''
        .section .text
        .global _start
    _start:
        l.movhi r0, 0
        la      r3, _start                  # where it runs, to on-chip RAM: the PSRAM holds it
        l.sw    0x3004(r0), r3
        l.j     .
    '''
    t.assemble(program, 'program')
    program = t.folder.joinpath('program-code.bin').read_bytes()
    header = bytearray(512)
    header[0x000:0x00c] = bytes.fromhex('0000 0200') + b'BLDR' + bytes.fromhex('00 01 05 00')      # flags: the code is called; no sum
    header[0x020:0x030] = struct.pack('<4I', 0x02000000, 17, -(-len(program) // 512), 0x02000000)
    header[0x038:0x040] = bytes.fromhex('00 08 00 00 0f c0 13 03')
    header[0x040:0x044] = struct.pack('<I', 5)
    header[0x04c:0x04c + len(code)] = code
    header[0x1fe:0x200] = b'\x55\xaa'
    volume = bytes(header) + piece.ljust(16 * 512, b'\0') + program.ljust(512 * -(-len(program) // 512), b'\0')
    flash = t.write('flash.img', volume.ljust(2 << 20, b'\xff'))
    table = bytearray(512)                               # a card: a partition table, the same volume in a partition from sector 64
    table[0x1be:0x1ce] = bytes.fromhex('00 000000 0c 000000') + struct.pack('<2I', 64, 2048 - 64)
    table[0x1fe:0x200] = b'\x55\xaa'
    card = t.write('card.img', (bytes(table).ljust(64 * 512, b'\0') + volume).ljust(1 << 20, b'\0'))
    for what, args in (('from the flash', ['--flash', t.folder / flash]), ('from a partition of a card', ['--no-flash', '--sd', card])):
        r = t.emu(args + ['--dump', '3000:10:end.bin'], seconds=1.5, out=False)
        runs, at, stack, back = struct.unpack('<4I', r.file('end.bin'))
        t.eq(runs, 0x600d, f'{what}: the mark of the piece\'s routine, called by the header\'s code')
        t.eq(back, 0x4a4c + 4 * 15, f'{what}: where the routine returns to: behind the code\'s l.jalr r7')
        t.eq(at, 0x02000000, f'{what}: the mark of the program, loaded to the PSRAM and entered')
        t.check(r.logged(r'^the PSRAM is started'), f'{what}: the PSRAM was not started')


def words_of(text):
    """The numbers of the .word lines of a source, in order."""
    out = []
    for line in text.splitlines():
        line = line.split('#')[0].strip()
        if line.startswith('.word'):
            out += [int(x, 0) for x in line[5:].replace(',', ' ').split()]
    return out


def has_run(words, part):
    return any(words[i:i + len(part)] == part for i in range(len(words) - len(part) + 1))


def test_tables(t):
    """The words a page lists in its text are the ones its example writes. No run: nothing here is assembled."""
    for table, example in (('soc/audio.md#Start', SOUND), ('soc/capture.md#Start', CAPTURE), ('soc/jpeg.md#Reset, both ways', 'soc/jpeg.md#Example'),
                           ('soc/jpeg.md#Reset, both ways#2', 'soc/jpeg.md#Example'), ('soc/display.md#Set-up', SCREEN)):
        listed = [int(x, 16) for x in ' '.join(t.text(table)).split()]
        t.check(has_run(words_of(t.block(example, build=False)), listed), f'the words of "{table}" are not, in this order, among the .word lines of "{example}"')
    # the panel's commands: each line of the text is a command and its data; the program's table has them as bytes behind two of its own
    listed = [[int(x, 16) for x in l.split('then')[0].split()] for l in t.text('camera/screen.md#Set-up')]
    table = []
    for line in t.block(SCREEN, build=False).splitlines():
        line = line.split('#')[0].strip()
        if line.startswith('.byte') and line.count(',') >= 2:
            table.append([int(x, 0) for x in line[5:].split(',')][2:])
    wanted = [[0x36, 0xa0] if c == [0x36, 0x00] else c for c in listed]          # the program sends 36 a0, as its page says
    t.check(len(listed) == 31 and has_run(table, wanted), 'the commands of "camera/screen.md#Set-up" are not, in this order, in the program\'s table')
