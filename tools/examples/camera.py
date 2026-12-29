"""The tests of tools/examples_camera.py: the reference's examples on the camera.

As in tests.py, an example is named by its page and heading, and lines of the test's own stand
around it. What the emulator can be asked (its log, a trace of the writes) the camera cannot: here a
result is what the example left in registers and memory, or a time by timer 0, whose clock is the
32768 Hz oscillator and not the CPU's.
"""
import io
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import tests as T

T.X_STARTUP = 'soc/programs.md#The start-up of the examples'
MAIN = sys.modules['__main__']                 # tools/examples_camera.py
BACK, HARNESS, NAMES = MAIN.BACK, MAIN.HARNESS, ''

GPIO, UART = 'soc/gpio.md#Example', 'soc/uart.md#Example'
TIMER, IRQ = 'soc/timers.md#Example: a regular interrupt', 'soc/interrupts.md#Example'
ADC, KEYS = 'soc/adc.md#Example', 'camera/keys.md#Example'
KEPT = 0x34d0

# Timer 0 counts at 32768 Hz up to TMR0_PR, 0x3fff in the start-up: half a second a turn.
START = '    wr      TMR0_CNT, 0\n'
STOP = '    l.mfspr r12, r0, TMR0_CNT\n'


def test_start_up(t):
    """alone: the change of clock, and `delay`"""
    r = t.run([START, '    wait 100\n', STOP, '    out 0, r12\n    out 1, r1\n'])
    t.near(r.words[0], 3277, 7, 'ticks of 1/32768 s in `wait 100`')
    t.eq(r.words[1], 0x02400000, 'the stack')


def test_gpio(t):
    """alone; the lamp lights for a moment"""
    r = t.run([GPIO, '    out 0, r5\n    l.mfspr r3, r0, GPIOB\n    out 1, r3\n    wait 300\n'
                     '    clrb GPIOB, 1\n    l.mfspr r3, r0, GPIOB\n    out 2, r3\n'])
    t.eq(r.words[0], 1, 'r5, the level of PB3')
    t.eq(r.words[1] & 1, 1, 'PB0 read back')
    t.eq(r.words[2] & 1, 0, 'PB0 read back after it was cleared')


def test_uart(t):
    """alone: how long a byte takes. Nobody reads the byte"""
    text = t.block(UART)
    send, cut, _ = text.partition('2:  l.mfspr r4, r0, UART0_STA')
    t.check(bool(cut), 'the example no longer has its receiving part at 2:')
    count = '    wr FRC_CON, 0\n    wr FRC_PR, 0xffffffff\n' \
            '    wr FRC_CNT, 0\n    wr FRC_CON, FRC_CON_RUN\n'
    mark = "    l.addi  r3, r0, 'A'"
    t.check(mark in send, 'the example no longer sends an A')
    r = t.run([send.replace(mark, count + mark), '    l.mfspr r5, r0, FRC_CNT\n    out 0, r5\n'])
    # 10 bits of 1250 cycles; when the bit comes, before or after the stop bit, is not known
    t.check(9 * 1250 <= r.words[0] <= 10 * 1250 + 400,
            f'{r.words[0]} cycles for a byte, 11250 to 12900 expected')
    t.note(f'{r.words[0]} cycles from the byte to its bit 1')


def test_timer_interrupt(t):
    """alone: 1000 interrupts"""
    handler = t.block(IRQ).rstrip().rsplit('\n', 1)[0] + '\n'
    work = '''
        l.lwz   r3, 0(r13)
        l.addi  r7, r7, 1
        l.addi  r8, r8, 1
        l.sfltui r3, 1000
        l.bf    program
        l.mfspr r12, r0, FRC_CNT
        out     0, r3
        out     1, r7
        out     2, r8
        out     3, r14
        out     4, r12
    '''
    r = t.run(['    li r14, 0x12345678\n    li r13, 0x02200000\n    l.sw 0(r13), r0\n'
               '    li r7, 0\n    li r8, 0\n'
               '    wr FRC_CON, 0\n    wr FRC_PR, 0xffffffff\n'
               '    wr FRC_CNT, 0\n    wr FRC_CON, FRC_CON_RUN\n',
               TIMER, handler, work], seconds=1.2)
    t.eq(r.words[0], 1000, 'the word the handler counts in')
    t.check(r.words[1] == r.words[2] and r.words[1] > 1000,
            f'the two counters: {r.words[1]}, {r.words[2]}')
    t.eq(r.words[3], 0x12345678, 'r14')
    t.near(r.words[4] / 144e6, 1.0, 0.002, 'seconds for 1000 interrupts, by the CPU\'s clock')


def test_free_running_counter(t):
    """alone"""
    r = t.run(['soc/timers.md#Example: the free-running counter', '    out 0, r5\n'])
    t.near(r.words[0], 1440200, 1500, 'r5, the count after 10 ms')
    t.note(f'the count: {r.words[0]}')


def test_adc_and_keys(t):
    """alone, no key held"""
    r = t.run([ADC, KEYS, '    out 0, r5\n    out 1, r6\n'])
    t.check(r.words[0] >= 1000, f'the reading with no key held: {r.words[0]}')
    t.eq(r.words[1], 7, 'the key decided with none held')


def test_key_held(t):
    """a person: M held for the length of it"""
    r = t.run([ADC, KEYS, '    out 0, r5\n    out 1, r6\n'])
    t.note(f'the reading {r.words[0]}, the key decided {r.words[1]} (M is 2)')
    t.eq(r.words[1], 2, 'the key decided with M held')


def test_clock(t):
    """alone: to 144 MHz, timed by the 32768 Hz oscillator"""
    source = t.macros() + '''
        .section .text
        .global _start
    _start:
        l.movhi r0, 0
        l.movhi r1, 0x0240
        clrb    CPU_SR, CPU_SR_IE50 | CPU_SR_IE80
        wr      WDT_CON, WDT_CON_FEED | 5
        clrb    DCACHE_CON, DCACHE_CON_EN
    ''' + t.block('soc/clocks-power.md#Example: to 144 MHz') + '''
        wr      WDT_CON, WDT_CON_FEED | 5
        wr      TMR0_CNT, 0
        li      r4, 2400000
    1:  l.addi  r4, r4, -1
        l.sfnei r4, 0
        l.bf    1b
        l.mfspr r12, r0, TMR0_CNT
        out     0, r12
        done
    ''' + BACK
    r = t.emu(t.assemble(source) + ['--entry', '2000000'])
    t.eq(t.symbol('to_144') % 32, 0, 'to_144\'s address modulo 32')
    t.near(r.words[0], 3277, 5, 'ticks of 1/32768 s for 14,400,000 cycles')


def test_clock_gate(t):
    """alone; what the ADC reads with its gate closed is noted"""
    adc = t.block(ADC).split('\n', 1)
    r = t.run(['    l.mfspr r10, r0, CLK_GAT0\n    l.mfspr r11, r0, CLK_GAT1\n',
               'soc/clocks-power.md#Example: a clock gate',
               '    l.mfspr r5, r0, CLK_GAT0\n    out 0, r5\n    out 1, r10\n'
               '    l.mfspr r5, r0, CLK_GAT1\n'
               '    out 2, r5\n    out 3, r11\n',
               adc[1], '    out 4, r5\n    clrb CLK_GAT0, CLK_GAT0_ADC\n'])
    t.eq(r.words[0], r.words[1] | 1 << 29, 'CLK_GAT0 afterwards: as before, with bit 29 set')
    t.eq(r.words[2], r.words[3] & ~4, 'CLK_GAT1 afterwards: as before, with bit 2 clear')
    t.note(f'the ADC\'s reading with its gate closed: {r.words[4]}')


COUNT = f'''
    wr      TMR0_PR, 0xffff
    wr      TMR0_CNT, 0
1:  l.mfspr r3, r0, TMR0_CNT
    l.sw    {KEPT + 4:#x}(r0), r3
    l.j     1b
'''


def test_watchdog(t):
    """alone; the camera restarts twice"""
    lines = t.block('soc/clocks-power.md#Example: the watchdog').splitlines()
    t.check(len(lines) == 4 and 'WDT_CON_RESET' in lines[3],
            'the example\'s four lines are not those known')
    long = '    li r5, 4\n1:  li r4, 120000000\n2:  l.addi r4, r4, -1\n' \
           '    l.sfnei r4, 0\n    l.bf 2b\n' \
           '    l.addi r5, r5, -1\n    l.sfnei r5, 0\n    l.bf 1b\n'
    r = t.run(lines[:3] + [long], seconds=21)
    t.check(r.took > 19, f'stopped, the program went on for {r.took:.1f} s, 20 expected')
    kept = f'    li r3, 0x57444f47\n    l.sw {KEPT:#x}(r0), r3\n    l.sw {KEPT + 4:#x}(r0), r0\n'
    for what, line, low, high in (('fed once', lines[0], 1.77, 1.82),
                                  ('told to reset', lines[3][1:], 0.005, 0.01)):
        ram = t.assemble(t.fragment([kept, line, COUNT], end=''))
        r = t.on_camera(ram, seconds=4, back=False, reads=[(KEPT, 8)])
        t.check(not r.came_back, f'{what}: the program came to an end')
        mark, ticks = struct.unpack('<2I', r.reads[0])
        t.eq(mark, 0x57444f47, f'{what}: the mark in on-chip RAM')
        t.check(low <= ticks / 32768 <= high, f'{what}: the reset came after {ticks / 32768:.4f} s')
        t.note(f'{what}: the reset came after {ticks / 32768:.4f} s')


def test_caches(t):
    """alone: what the RAM itself holds"""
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
    # the example's first part empties the data cache: the words are stored after it
    example = t.block('soc/cpu.md#Example')
    switch_on, _, loop = example.partition('\n\n')
    other = loop.replace('l.mtspr r0, r5, DCACHE_WBADR', 'l.mtspr r0, r5, DCACHE_WBINVADR')
    t.check(other != loop, 'the line that writes DCACHE_WBADR is not the one known')
    for what, parts, whole in (('the example', [switch_on, store, loop], True),
                               ('without its loop', [switch_on, store], False),
                               ('with DCACHE_WBINVADR', [switch_on, store, other], True)):
        r = t.run(parts, args=['--dump', '2280000:2800:ram.bin'])
        ram = r.file('ram.bin')
        n = sum(ram[i:i + 4] == b'\xa5' * 4 for i in range(8, 10008, 4))
        t.check(n == 2500 if whole else n < 2500, f'{what}: {n} of the 2500 words are in the RAM')
        t.eq(ram[:8] + ram[10008:10016], bytes(16),
             f'{what}: the bytes before and behind the range')
        t.note(f'{what}: {n} of 2500 words in the RAM')


def test_dma_copy(t):
    """alone"""
    T.test_dma_copy(t)


def test_rotation(t):
    """alone"""
    T.test_rotation(t)


def test_rle(t):
    """alone"""
    T.test_rle(t)


def test_flash_identity(t):
    """alone; reads only"""
    r = t.run([T.FLASH, '    out 0, r5\n'])
    t.check(r.words[0] in (0x5e4015, 0x856015), f'r5, the identity: {r.words[0]:#x}')


def test_flash_read(t):
    """alone; reads only"""
    words = ''.join(f'    l.lwz r3, {4 * i}(r7)\n    out {i}, r3\n' for i in range(4))
    r = t.run([T.FLASH, 'camera/flash.md#Example', '    li r7, 0x02100000\n' + words])
    got = struct.pack('<4I', *r.words[:4])
    t.eq(got[4:8], b'BLDR', 'bytes 4 to 7 of the flash')
    t.note(f'the 16 bytes: {got.hex()}')


def test_pmic(t):
    """alone; the backlight comes on"""
    r = t.run([T.PMIC, '    l.addi r5, r0, 0x54\n    l.jal pmic_read\n    out 0, r6\n'])
    t.eq(r.words[0] & 0x40, 0x40, 'bit 6 of register 0x54 read again')


def test_turning_on(t):
    """alone; run in a camera that is on already"""
    source = t.pmic_only = T.pmic_routines(t)
    look = ''.join(f'    l.addi r5, r0, {n:#x}\n    l.jal pmic_read\n    out {i}, r6\n'
                   for i, n in enumerate((0x40, 0x42, 0x44, 0x54, 0x58, 0x5a)))
    r = t.run(['    l.j after_routines\n' + source + 'after_routines:\n',
               'camera/power.md#Example: turning on',
               look, '    out 6, r7\n'])
    for i, (n,
            value) in enumerate(((0x40, 0x16), (0x42, 0x50), (0x44, 0x00), (0x54, 0x21),
                                 (0x5a, 0x08))):
        at = i if n != 0x5a else 5
        t.eq(r.words[at], value, f'the PMIC\'s register {n:#x}')
    t.eq(r.words[4] & 8, 8, 'bit 3 of the PMIC\'s register 0x58')


def test_turning_off(t):
    """a person: the camera goes off, or not, with the cable in. The last test"""
    ram = t.assemble(t.fragment([T.PMIC, '    wait 1000\n', 'camera/power.md#Example: turning off'],
                                end=''))
    if t.camera is None:
        return
    for flag, name in zip(ram, ram[1:]):
        if flag == '--ram':
            at, name = name.split(':')
            t.camera.loader()
            t.camera.write(int(at, 16), t.file(name).ljust(-(-len(t.file(name)) // 4) * 4, b'\0'))
    t.camera.call(0x02000000)
    t.note('started: look whether the camera went off')


def test_sensor_and_capture(t):
    """alone; the picture is to be looked at: picture.png"""
    from PIL import Image
    r = t.run(T.sensor_parts(t) + ['    wait 1500\n', T.CAPTURE], seconds=5,
              args=['--dump', '2100000:1c200:picture.bin'])
    t.eq(r.words[0], 0x39, 'the ID read')
    picture = r.file('picture.bin')
    luma, chroma = picture[:76800], picture[76800:]
    y = Image.frombytes('L', (320, 240), luma)
    v = Image.frombytes('L', (160, 120), chroma[0::2]).resize((320, 240))
    u = Image.frombytes('L', (160, 120), chroma[1::2]).resize((320, 240))
    Image.merge('YCbCr', (y, u, v)).convert('RGB').save(t.folder / 'picture.png')
    t.check(len(set(luma)) > 8, f'only {len(set(luma))} levels of brightness in the picture')


def test_back_to_the_loader(t):
    """alone: the example of soc/boot.md in place of the harness's own way back"""
    r = t.run(['    keep_results\n', 'soc/boot.md#Example'], end='')
    t.check(r.took < 12, f'the loader came after {r.took:.1f} s')


def test_usb(t):
    """alone, the computer at the other end of the cable"""
    look = '''
        li      r5, 0
        li      r11, 40000000
    1:  l.addi  r11, r11, -1
        l.sfeqi r11, 0
        l.bf    3f
        l.mfspr r3, r0, USB0_INTRUSB
        l.or    r5, r5, r3
        l.andi  r3, r3, 4
        l.sfeqi r3, 0
        l.bf    1b
        out     0, r5
        wr      WDT_CON, WDT_CON_FEED | 5
        li      r11, 40000000
    2:  l.addi  r11, r11, -1
        l.sfeqi r11, 0
        l.bf    3f
        l.mfspr r3, r0, USB0_INTRUSB
        l.mfspr r3, r0, USB0_INTRTX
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
        l.mfspr r3, r0, USB0_TXCSRL
        out     5, r3
    3:  out     6, r10
    '''
    count = '    l.addi  r10, r10, 1\n'
    example = T.fill(t, t.block('soc/usb.md#Example'), '1:  wait    1', count + '1:  wait    1')
    r = t.run(['    l.addi  r10, r0, 0\n', example, look], seconds=4)
    t.eq(r.words[0] & 4, 4, 'bit 2 of USB0_INTRUSB: the bus reset')
    t.eq(r.words[1], 1, 'bit 0 of USB0_INTRTX')
    t.eq(r.words[2], 8, 'USB0_RXCOUNT')
    setup = struct.pack('<2I', *r.words[3:5])
    # the first request is one of two: the device's description, or its new address
    t.check(setup[:5] == bytes.fromhex('8006000100') or setup[:2] == bytes.fromhex('0005'),
            f'the bytes at 0x8000 are no first request: {setup.hex()}')
    t.note(f'the request {setup.hex()}; looks at USB1_04 {r.words[6]}')


def test_sd(t):
    """alone, a card in; reads only"""
    r = t.run(['soc/sd.md#Example', '    out 0, r7\n'], args=['--dump', '2100000:200:sector.bin'],
              seconds=2)
    sector = r.file('sector.bin')
    t.eq(sector[510:], b'\x55\xaa', 'the last two bytes of sector 0')
    t.note(f'the card\'s address {r.words[0] >> 16:#x}; '
           f'the first partition\'s entry {sector[446:462].hex()}')


def test_jpeg(t):
    """alone: a file, read by an ordinary JPEG reader"""
    from PIL import Image
    w, h = 320, 240
    luma = bytes(128 + int(100 * ((x // 40 + y // 40) % 2 - 0.5) * (x / w))
                 for y in range(h) for x in range(w))
    t.write('picture.bin', luma + b'\x80' * (w * h // 2))
    t.write('tables.bin', T.jpeg_tables())
    tables = '''
        li      r5, 0x02180000              # the tables, from the RAM to 0x66000
        li      r6, 0x66000
        l.addi  r7, r0, 1024
    1:  l.lwz   r3, 0(r5)
        l.sw    0(r6), r3
        l.addi  r5, r5, 4
        l.addi  r6, r6, 4
        l.addi  r7, r7, -1
        l.sfnei r7, 0
        l.bf    1b
    '''
    example = T.fill(t, t.block('soc/jpeg.md#Example'), '#   here: the tables at 0x66000', tables)
    r = t.run([example, '    out 0, r5\n    out 1, r6\n'],
              args=['--ram', '2180000:tables.bin', '--ram', '2100000:picture.bin', '--dump',
                    '2200000:10000:file.bin'])
    t.eq(r.words[0] & 0x40, 0x40, 'bit 6 of JPEG0_FLG, in r5')
    end = r.words[1] - 0x02200000
    data = r.file('file.bin')
    t.check(0 < end <= 0x10000, f'r6, the file\'s end: {r.words[1]:#x}')
    mark = data.rfind(b'\xff\xd9', 0, end)
    t.check(data[:2] == b'\xff\xd8' and end - 9 <= mark,
            'the file does not begin or end as a JPEG file')
    picture = Image.open(io.BytesIO(data[:mark + 2]))
    t.eq(picture.size, (w, h), 'the size of the picture')
    worst = max(abs(a - b) for a, b in zip(picture.convert('L').tobytes(), luma))
    t.check(worst <= 24, f'a pixel differs by {worst}')
    t.note(f'{end} bytes; the worst pixel differs by {worst}')


def test_sound_played(t):
    """a person, or a microphone: a second of 500 Hz"""
    import math
    samples = struct.pack('<16000h', *(int(12000 * math.sin(2 * math.pi * 500 * i / 16000))
                                       for i in range(16000)))
    t.write('samples.bin', samples)
    text = t.block('soc/audio.md#Example: a block played')
    go = '    wr      SPK_CMD, SPK_CMD_START'
    t.check(go in text, 'the line that starts the block is not the one known')
    r = t.run([T.SOUND, text.replace(go, '    wr TMR0_PR, 0xffff\n' + START + go), STOP,
               '    out 0, r12\n'],
              args=['--ram', '2100000:samples.bin'], seconds=2)
    t.near(r.words[0] / 32768, 1.001, 0.003, 'seconds from the start to the amplifier off')


def test_sound_recorded(t):
    """alone; the block is to be looked at"""
    r = t.run([T.SOUND, 'soc/audio.md#Example: a block recorded'], seconds=1,
              args=['--dump', '2100000:2020:block.bin'])
    block = r.file('block.bin')
    wave = struct.unpack('<4096h', block[:8192])
    t.eq(block[8192:], bytes(32), 'the bytes behind the block')
    t.check(len(set(wave)) > 16, f'only {len(set(wave))} values in the block')
    t.note(f'samples from {min(wave)} to {max(wave)}, {len(set(wave))} values')


def test_pwm(t):
    """a person: the lamp at 25 per cent for 2 s, then full for 1 s"""
    r = t.run(['soc/timers.md#Example: PWM output', '    wait 2000\n'
               '    clrb GPIOB_FEN, 1\n    setb GPIOB, 1\n    wait 1000\n    clrb GPIOB, 1\n'
               '    clrb TMR0_CON, TMR0_CON_PWM\n'], seconds=3.5)
    t.note('look: dimmed for 2 s, then full for 1 s')


def test_printer(t):
    """a person: paper in; two rows of squares, and the feed"""
    r = t.run(['    wr TMR0_PR, 0xffff\n' + START, 'camera/printer.md#Example', STOP,
               '    out 0, r12\n    out 1, r14\n    out 2, r20\n    out 3, r5\n'], seconds=3)
    t.note(f'{r.words[0] / 32768:.2f} s, r14 {r.words[1]} (0 after the feed), '
           f'the pulse {r.words[2]} units')
    t.near(r.words[0] / 32768, 1.51, 0.03, 'seconds for the whole job')


def screen(t, edit=lambda s: s):
    """The program of camera/screen.md: its last loop goes back to the loader after 4 s."""
    def whole(source):
        t.check(source.count('\nforever:') == 1,
                'the program no longer has its last loop, forever:')
        head, tail = edit(source).split('\nforever:')
        stay = '''
    l.movhi r11, 0x0400                     # 67 million turns of 6 cycles: 2.8 s
    li      r3, 0x50006
    l.mtspr r0, r3, WDT_CON
1:  l.addi  r11, r11, -1
    l.sfnei r11, 0
    l.bf    1b
    l.j     harness_done
'''
        head = head.replace('    .section .text\n', NAMES + HARNESS + '    .section .text\n', 1)
        text, sep, data = tail.partition('    .section .bytes')
        return head + stay + '\nforever:' + text + BACK + sep + data
    return t.on_camera(t.program(T.SCREEN, whole) + ['--entry', '2000000'], seconds=6)


def test_screen(t):
    """a person: eight bars, a black square at the top left"""
    global NAMES
    NAMES = missing_macros(t)
    screen(t)
    t.note('look: white, yellow, cyan, green, magenta, red, blue, black; '
           'a black square at the top left')


def missing_macros(t):
    """The start-up's macros that the screen's program does not define itself."""
    have = t.block(T.SCREEN, build=False)
    out, keep = [], False
    for line in t.block(T.X_STARTUP, build=False).splitlines():
        if line.strip().startswith('.macro'):
            keep = f'.macro {line.split()[1]} ' not in ' '.join(have.split())
        if keep:
            out.append(line)
        if line.strip() == '.endm':
            keep = False
    return '\n'.join(out) + '\n'


def test_next_frame(t):
    """a person: the same bars with a black band across"""
    global NAMES
    NAMES = missing_macros(t)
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
    screen(t, lambda s: s.replace('\nforever:', band + example + '\nforever:'))
    t.note('look: the bars with a black band across, below the middle of the upper half')


def test_first_program(t):
    """a person: PA7, the blue LED, is the UART's output: it flickers every half second"""
    def ends(source):
        line = '    l.jal   feed                  # well within the watchdog\'s 1.8 s\n'
        t.check(source.count(line) == 1,
                'the loop\'s line that feeds the watchdog is not the one known')
        count = '    l.addi  r20, r20, -1\n    l.sfeqi r20, 0\n    l.bf harness_done\n'
        head, tail = source.replace(line, line + count).split('again:\n', 1)
        text, sep, data = tail.partition('    .section .bytes')
        head = head.replace('    .section .text\n',
                            all_macros(t) + HARNESS + '    .section .text\n', 1)
        return head + '    l.addi  r20, r0, 5\nagain:\n' + text + BACK + sep + data
    r = t.on_camera(t.program(T.FIRST, ends) + ['--entry', '2000000'], seconds=4)
    t.note(f'five lines sent, back after {r.took:.1f} s')


def all_macros(t):
    out, keep = [], False
    for line in t.block(T.X_STARTUP, build=False).splitlines():
        keep = keep or line.strip().startswith('.macro')
        if keep:
            out.append(line)
        if line.strip() == '.endm':
            keep = False
    return '\n'.join(out) + '\n'
