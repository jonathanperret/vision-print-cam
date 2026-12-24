#!/usr/bin/env python3
"""The media test program's checks (run_emu_checks.sh, session `media`). Host only.

    python3 tools/check_media.py make DIR           the JPEG files the card gets in /IN; prints mkfat32.py's arguments
    python3 tools/check_media.py results DIR        what the program left in /OUT of DIR/media-after.img: pictures (against Pillow), sound
"""
import io
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageOps

sys.path.insert(0, str(Path(__file__).resolve().parent))
failed = []


def check(what, ok, more=''):
    print('  %-70s %s %s' % (what, 'ok' if ok else 'FAILED', more))
    if not ok:
        failed.append(what)


def drawing(w, h):
    """smooth, with a different colour in each corner, so that turns and mirrors show"""
    im = Image.new('RGB', (64, 48))
    for y in range(48):
        for x in range(64):
            im.putpixel((x, y), (40 + 3 * x, 40 + 4 * y, 200 - 2 * x))
    im = im.resize((w, h), Image.BILINEAR)
    d = ImageDraw.Draw(im)
    d.rectangle([w // 20, h // 20, w // 3, h // 3], fill=(230, 30, 30))
    d.ellipse([w * 3 // 5, h * 3 // 5, w * 19 // 20, h * 19 // 20], fill=(20, 40, 230))
    d.rectangle([w * 3 // 4, h // 12, w * 7 // 8, h // 4], fill=(245, 245, 235))
    return im


def jpeg(im, **options):
    out = io.BytesIO()
    im.save(out, 'JPEG', **options)
    return out.getvalue()


def cases():
    """name -> (file, what it should show or the error, decoded by the hardware)"""
    c = {}
    big = drawing(640, 480)
    c['A420'] = (jpeg(big, quality=90, subsampling=2), big, True)
    c['B422'] = (jpeg(big, quality=85, subsampling=1), big, True)
    small = drawing(320, 240)
    c['C444'] = (jpeg(small, quality=90, subsampling=0), small, False)
    tall = drawing(500, 700).convert('L')
    c['DGREY'] = (jpeg(tall, quality=90), tall, False)
    im = drawing(2048, 1536)
    c['E3MP'] = (jpeg(im, quality=80, subsampling=2), im, True)
    im = drawing(4000, 3000)
    c['F12MP'] = (jpeg(im, quality=75, subsampling=2), im, False)
    c['GPROG'] = (jpeg(big, quality=80, progressive=True), 'progressive JPEG', None)
    exif = Image.Exif()
    exif[0x112] = 6
    c['HTURN'] = (jpeg(big, quality=90, subsampling=2, exif=exif.tobytes()), big.transpose(Image.ROTATE_270), True)
    # a large photo as the stock firmware stores one, with a preview at its end: the preview is what is shown (here it differs)
    preview = ImageOps.flip(drawing(640, 480))
    whole = jpeg(drawing(1600, 1200), quality=80, subsampling=2)
    c['ISTOCK'] = (whole + jpeg(preview, quality=85, subsampling=2) + b'\0\0\0\0JRX\0' + struct.pack('>I', len(whole)), preview, True)
    c['JCUT'] = (c['A420'][0][:len(c['A420'][0]) // 2], 'damaged file', None)
    c['KNOT'] = (b'not a picture at all, only text\n' * 40, 'not a JPEG file', None)
    c['LRST'] = (jpeg(big, quality=85, subsampling=2, restart_marker_rows=1), big, True)
    odd = drawing(333, 217)
    c['MODD'] = (jpeg(odd, quality=92, subsampling=2), odd, True)
    cmyk = small.convert('CMYK')
    c['NCMYK'] = (jpeg(cmyk, quality=90), 'unsupported JPEG', None)
    return c


def fitted(im, w, h):
    """as large as fits in w x h with its shape, even numbers, centred: (x, y, w, h)"""
    iw, ih = im.size
    fw, fh = (w, (w * ih + iw // 2) // iw) if iw * h >= ih * w else ((h * iw + ih // 2) // ih, h)
    fw, fh = max(min(fw, w), 2) & ~1, max(min(fh, h), 2) & ~1
    return ((w - fw) // 2 & ~1, (h - fh) // 2 & ~1, fw, fh)


def difference(a, b):
    return sum(abs(x - y) for x, y in zip(a, b)) / max(len(a), 1)


def screen(name, data, want):
    """NV21 320 x 240 against Pillow's idea of it"""
    if len(data) != 115200:
        return check('%s: a picture on the screen' % name, False, '%d bytes' % len(data))
    x, y, w, h = fitted(want, 320, 240)
    ref = Image.new('YCbCr', (320, 240), (0, 128, 128))
    ref.paste(want.convert('YCbCr').resize((w, h), Image.BILINEAR), (x, y))
    luma, cb, cr = (c.tobytes() for c in ref.split())
    d = difference(data[:76800], luma)
    half = [(2 * j) * 320 + 2 * i for j in range(120) for i in range(160)]
    dv = difference(data[76800::2], bytes(cr[k] for k in half))
    du = difference(data[76801::2], bytes(cb[k] for k in half))
    check('%s: on the screen as Pillow decodes it' % name, d < 6 and du < 6 and dv < 6, '(mean difference Y %.1f U %.1f V %.1f)' % (d, du, dv))


def stretch(data):
    """the stock contrast stretch (apx/src/photo.rs)"""
    hist = [0] * 64
    for v in data:
        hist[v >> 2] += 1
    cut, total, low, high = 2 * len(data) // 100, 0, 255, 0
    for i in range(64):
        total += hist[i]
        if total > cut:
            low = 4 * i
            break
    total = 0
    for i in range(63, -1, -1):
        total += hist[i]
        if total > cut:
            high = 4 * i + 3
            break
    span = max(high - low, 1)
    off, half = (span + 5) // 10, span >> 1
    return bytes(min(max((min(max(v - low + off, 0), span) * 215 + half) // span + 20, 20), 235) for v in data)


def page(name, data, want):
    """384 dots x 512 lines, the photo's long side along the paper"""
    if len(data) != 384 * 512:
        return check('%s: a printed page' % name, False, '%d bytes' % len(data))
    want = want.convert('YCbCr').split()[0]
    if want.width < want.height:
        want = want.transpose(Image.ROTATE_270)
    x, y, w, h = fitted(want, 512, 384)
    part = stretch(want.resize((w, h), Image.BILINEAR).tobytes())
    ref = Image.new('L', (512, 384), 255)
    ref.paste(Image.frombytes('L', (w, h), part), (x, y))
    d = difference(data, ref.transpose(Image.ROTATE_270).tobytes())
    check('%s: the printed page' % name, d < 8, '(mean difference %.1f)' % d)


def results(d):
    from check_cards import Fat32
    files = Fat32(d / 'media-after.img').files()
    log = (d / 'media.log').read_text(errors='replace')
    for name, (data, want, hw) in cases().items():
        line = next((l.split('media: %s.JPG: ' % name)[1] for l in log.splitlines() if 'media: %s.JPG: ' % name in l), '')
        if isinstance(want, str):
            check('%s: refused, "%s"' % (name, want), line.startswith('error: ' + want), '' if line.startswith('error: ' + want) else line)
            continue
        check('%s: decoded by the %s' % (name, 'hardware' if hw else 'software'), (' hw ' if hw else ' sw ') in line, line)
        screen(name, files.get('/OUT/%s.NV2' % name, b''), want)
        page(name, files.get('/OUT/%s.PAG' % name, b''), want)
    encoded(d, files, log)
    sound(files, log)


def encoded(d, files, log):
    """the photos the hardware encoder made (the emulator's model of it) from the capture model's scene"""
    scene = (d / 'busy.pgm').read_bytes()[-640 * 480:]
    sizes = []
    for quality, most in ((90, 4), (60, 7), (30, 10)):
        data = files.get('/OUT/PHOTO%d.JPG' % quality, b'')
        try:
            im = Image.open(io.BytesIO(data))
            im.load()
        except OSError as e:
            check('PHOTO%d.JPG: a JPEG file' % quality, False, str(e))
            continue
        exif = im.getexif()
        when = exif.get_ifd(0x8769).get(0x9003)
        ok = im.size == (640, 480) and im.mode == 'RGB' and exif.get(0x110) == 'Print Camera 211646' and when == '2026:12:24 18:30:05'
        check('PHOTO%d.JPG: 640 x 480, camera and date in its Exif' % quality, ok, '' if ok else '%s %s %s' % (im.size, im.mode, when))
        luma = im.convert('YCbCr').split()[0].tobytes()
        worst = difference(luma, scene)
        check('PHOTO%d.JPG: Pillow reads the scene back from it' % quality, worst < most, '(mean difference %.1f, %d bytes)' % (worst, len(data)))
        sizes.append(len(data))
    check('a lower quality makes a smaller file', sizes == sorted(sizes, reverse=True) and len(sizes) == 3)
    check('the file shown was printed', 'media: print Ok(Report { lines: 512,' in log)


def sound(files, log):
    """the recording of the emulator's invented microphone: a triangle of 500 Hz, so at 16 kHz every step is 1000"""
    w = files.get('/OUT/MIC.WAV', b'')
    n = (len(w) - 44) // 2
    check('MIC.WAV: a WAV file of at least four seconds', w[:4] == b'RIFF' and n >= 4 * 16000, '(%d samples)' % n)
    if n < 2:
        return
    rate = struct.unpack_from('<I', w, 24)[0]
    check('MIC.WAV: the measured rate is within 0.5 %', abs(rate - 16000) <= 80, '(%d Hz)' % rate)
    s = struct.unpack('<%dh' % n, w[44:44 + 2 * n])
    gaps = sum(1 for a, b in zip(s, s[1:]) if abs(b - a) != 1000)
    check('MIC.WAV: no sample lost or repeated', gaps == 0 and ' 0 blocks lost' in log, '(%d breaks in the wave)' % gaps)


if __name__ == '__main__':
    what, d = sys.argv[1], Path(sys.argv[2])
    if what == 'make':
        (d / 'in').mkdir(exist_ok=True)
        for name, (data, _, _) in cases().items():
            (d / 'in' / (name + '.JPG')).write_bytes(data)
            print('IN/%s.JPG=%s' % (name, d / 'in' / (name + '.JPG')))
    else:
        results(d)
    sys.exit(1 if failed else 0)
