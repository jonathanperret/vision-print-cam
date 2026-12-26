#!/usr/bin/env python3
"""Rebuild and rerun the five reference-check programs in the emulator, and check each result.

Usage: python3 reference-check/tests/run_all.py   (needs or1k-elf-* binutils, emu/target/release/vpcemu)
Artifacts (.o, .elf, code.bin, bytes.bin, card and flash images, logs, PNG and WAV) stay in each test folder.
"""
import glob, os, struct, subprocess, sys, wave, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
EMU = os.path.join(HERE, '..', '..', 'emu', 'target', 'release', 'vpcemu')
results = []


def sh(cmd, cwd):
    return subprocess.run(cmd, cwd=cwd, shell=True, capture_output=True)


def build(folder, src):
    base = os.path.splitext(src)[0]
    for cmd in [f'or1k-elf-as -o {base}.o {src}',
                f'or1k-elf-ld -Ttext=0x02000000 --section-start=.bytes=0x02001000 -o {base}.elf {base}.o',
                f'or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 {base}.elf code.bin',
                'or1k-elf-objcopy -O binary -j .bytes ' + f'{base}.elf bytes.bin']:
        r = sh(cmd, os.path.join(HERE, folder))
        if r.returncode:
            raise SystemExit(f'build failed in {folder}: {r.stderr.decode()}')


def emu(folder, args, log):
    p = sh(f'{EMU} {args} > {log} 2>&1', os.path.join(HERE, folder))
    return open(os.path.join(HERE, folder, log), 'rb').read().decode('latin-1')


def uart_lines(log_text):
    return [l.split('] ', 1)[1] for l in log_text.splitlines() if l.startswith('[uart')]


def png_rows(path):
    data = open(path, 'rb').read()
    pos, idat = 8, b''
    while pos < len(data):
        ln, = struct.unpack('>I', data[pos:pos + 4])
        typ, body = data[pos + 4:pos + 8], data[pos + 8:pos + 8 + ln]
        if typ == b'IHDR':
            w, h = struct.unpack('>II', body[:8])
        if typ == b'IDAT':
            idat += body
        pos += 12 + ln
    raw = zlib.decompress(idat)
    bpp, stride = 3, w * 3
    rows, prev, i = [], bytearray(stride), 0
    for y in range(h):
        f, line = raw[i], bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + ((a + b) >> 1)) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[x] = (line[x] + pr) & 255
        rows.append(bytes(line))
        prev = line
    return rows


def check(name, ok, detail):
    results.append((name, ok, detail))
    print(('PASS' if ok else 'FAIL'), name, '-', detail)


# 1. picture of our own drawing
build('01-screen', 'screen.S')
log = emu('01-screen', '--ram 02000000:code.bin --ram 02001000:bytes.bin --entry 02000000 --seconds 6 --shot 5:screen.png', 'run.log')
rows = png_rows(os.path.join(HERE, '01-screen', 'screen.png'))
px = lambda x, y: tuple(rows[y][x * 3:x * 3 + 3])
pink = px(0, 125)
ok = pink[0] > 200 and pink[0] > pink[1] + 20 and px(40, 125)[0] < 40 and px(0, 150)[0] < 40 and px(319, 50)[0] > 200
check('01 picture on screen', ok and 'backlight ON' in log,
      f'pixel (0,125) {pink}, (40,125) {px(40,125)}, (0,150) {px(0,150)}, (319,50) {px(319,50)}')

# 2. a timer interrupt changes the picture: the square flips every half second (1000 ticks a second)
build('02-timer-irq', 'irq.S')
os.makedirs(os.path.join(HERE, '02-timer-irq', 'scan'), exist_ok=True)
log = emu('02-timer-irq', '--ram 02000000:code.bin --ram 02001000:bytes.bin --entry 02000000 --seconds 4 --shot-every 0.1:scan/t', 'run.log')
levels = [png_rows(f)[120][160 * 3] for f in sorted(glob.glob(os.path.join(HERE, '02-timer-irq', 'scan', '*.png')))[4:]]
changes = sum(1 for a, b in zip(levels, levels[1:]) if abs(a - b) > 100)
check('02 timer interrupt changes the screen', min(levels) < 60 and max(levels) > 200 and changes >= 6 and 'watchdog expired' not in log,
      f'square centre between {min(levels)} and {max(levels)}, {changes} flips in 3.6 s')
# keep one image of each state for the report
d = [f for f, v in zip(sorted(glob.glob(os.path.join(HERE, '02-timer-irq', 'scan', '*.png'))), levels) if v < 60][0]
l_ = [f for f, v in zip(sorted(glob.glob(os.path.join(HERE, '02-timer-irq', 'scan', '*.png'))), levels) if v > 200][0]
import shutil
shutil.copy(d, os.path.join(HERE, '02-timer-irq', 'irq_dark.png'))
shutil.copy(l_, os.path.join(HERE, '02-timer-irq', 'irq_light.png'))
shutil.rmtree(os.path.join(HERE, '02-timer-irq', 'scan'))

# 3. eight sectors written to the card and read back
build('03-sd-rw', 'sdrw.S')
with open(os.path.join(HERE, '03-sd-rw', 'card.img'), 'wb') as f:
    f.write(b'\0' * (16 * 1024 * 1024))
log = emu('03-sd-rw', '--ram 02000000:code.bin --ram 02001000:bytes.bin --entry 02000000 --seconds 8 --sd card.img --sd-out card_out.img', 'run.log')
u = ' '.join(uart_lines(log))
card = open(os.path.join(HERE, '03-sd-rw', 'card_out.img'), 'rb').read()
wrong = sum(1 for k in range(8) if card[(1000 + k) * 512:(1001 + k) * 512] != bytes(((i * 37) + 11) & 255 for i in range(k * 512, (k + 1) * 512)))
check('03 4 KiB written and read back', 'm=00000000 e=00000000' in u and wrong == 0,
      f'UART "{u.strip()}", card sectors wrong {wrong}')

# 4. a program started from a flash image through the BootROM
build('04-flash-boot', 'boot.S')
sh('python3 make_image.py flash.img', os.path.join(HERE, '04-flash-boot'))
log = emu('04-flash-boot', '--flash flash.img --seconds 2', 'run.log')
check('04 started from the flash by the BootROM', 'start-up source 5, the flash' in log and 'FLASH BOOT OK' in ' '.join(uart_lines(log)),
      'BootROM source 5 (the flash); UART ' + ' / '.join(uart_lines(log)[:1]))

# 5. sound: one second of a 1 kHz triangle, 16000 samples at 16 kHz
build('05-sound', 'sound.S')
log = emu('05-sound', '--ram 02000000:code.bin --ram 02001000:bytes.bin --entry 02000000 --seconds 3 --wav out.wav', 'run.log')
w = wave.open(os.path.join(HERE, '05-sound', 'out.wav'), 'rb')
s = struct.unpack('<%dh' % (w.getnframes() // 1 * 1), w.readframes(w.getnframes()))
start = next(i for i, v in enumerate(s) if v)
seg = s[start:start + 16000]
expect = [((i & 15) * 2000 - 8000) if (i & 15) < 8 else 8000 - ((i & 15) - 8) * 2000 for i in range(16000)]
err = max(abs(a - b) for a, b in zip(seg, expect))
zc = sum(1 for i in range(1, 16000) if seg[i - 1] < 0 <= seg[i])
check('05 sound: 1 kHz triangle plays', err == 0 and zc == 1000 and w.getframerate() == 16000,
      f'max error {err}, rising zero crossings {zc}, rate {w.getframerate()}')

failed = [r for r in results if not r[1]]
print(f'{len(results) - len(failed)} of {len(results)} checks pass')
sys.exit(1 if failed else 0)
