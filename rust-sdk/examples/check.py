#!/usr/bin/env python3
"""What run_emu_checks.sh's sessions left in emu-out/: did each example do what its first lines say? Host only."""
import io
import struct
import sys
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
OUT = HERE / 'emu-out'
sys.path.insert(0, str(HERE.parent / 'devices/tools'))
from check_cards import Fat32  # noqa: E402


def log(name):
    return (OUT / f'{name}.log').read_text(errors='replace')


def in_order(name, *texts):
    rest = log(name)
    for text in texts:
        assert text in rest, f'no "{text}"'
        rest = rest.split(text, 1)[1]


def shot(name):
    return Image.open(OUT / f'{name}.png').convert('RGB')


def near(pixel, colour):
    return max(abs(a - b) for a, b in zip(pixel, colour)) < 24


def screen():
    first, second = shot('screen-1'), shot('screen-2')
    for picture in first, second:
        assert near(picture.getpixel((2, 100)), (30, 60, 200)) and near(picture.getpixel((317, 100)), (255, 120, 180)), 'the band of colours'
        assert any(near(picture.getpixel((x, 185)), (255, 140, 0)) for x in range(320)), 'the ball'
        assert any(near(picture.getpixel((x, y)), (255, 255, 255)) for x in range(90, 230) for y in range(26, 42)), 'the text'
    assert first.crop((0, 160, 320, 210)).tobytes() != second.crop((0, 160, 320, 210)).tobytes(), 'the ball does not move'


def keys():
    in_order('keys', 'UP pressed', 'UP released', 'DOWN pressed', 'held: DOWN PRINT', 'held:\n')


def heard(name):
    raw = (OUT / f'{name}.wav').read_bytes()[44:]
    samples = struct.unpack(f'<{len(raw) // 2}h', raw)

    def pitch(start, seconds):      # by the times it goes up through zero
        part = samples[int(16000 * start):int(16000 * (start + seconds))]
        return sum(a < 0 <= b for a, b in zip(part, part[1:])) / seconds
    return samples, pitch


def sound():
    samples, pitch = heard('sound')
    assert not any(samples[:12000]), 'a sound before any key'
    for what, start, seconds, hz in ('the note', 1.1, .3, 440), ("the melody's first", 2.08, .1, 523), ("the melody's last", 2.95, .2, 1047), ('the held key', 4.1, .6, 880):
        assert abs(pitch(start, seconds) - hz) < 12, f'{what}: {pitch(start, seconds):.0f} Hz, not {hz}'
    assert not any(samples[-8000:]), 'a sound after the last'


def photo():
    in_order('photo', 'saved: Ok("/PHOTO001.JPG")')
    picture = Image.open(io.BytesIO(Fat32(OUT / 'photo-card.img').files()['/PHOTO001.JPG'])).convert('L')
    dark, light = picture.getextrema()
    assert picture.size == (640, 480) and light - dark > 100, 'the photo'
    dark, light = shot('photo').convert('L').getextrema()
    assert light - dark > 100, 'the live picture'


def print_():
    in_order('print', 'printer Ok("ready")', 'Ok(Report { lines: 20,')
    paper = Image.open(OUT / 'paper.png').convert('L')
    assert paper.crop((0, 0, 130, 20)).getextrema()[0] < 64, 'the text'
    greys = [paper.getpixel((384 - 16 * 14 + 14 * i + 7, 10)) for i in range(16)]
    assert greys == sorted(greys) and greys[-1] - greys[0] > 200, f'the greys: {greys}'


def files():
    in_order('files', '"line 1, ', '/HELLO.TXT', 'line 1 added', '"line 2, ', 'line 2 added')
    lines = Fat32(OUT / 'files-card.img').files()['/NOTES/LOG.TXT'].decode().splitlines()
    assert [line.split(',')[0] for line in lines] == ['line 1', 'line 2'], lines


def webcam():
    in_order('webcam', 'frame 640x480 of', 'frame 320x240 of', 'microphone: ', 'webcam: Unplugged')
    for name in 'frame01-640x480', 'frame04-320x240':
        dark, light = Image.open(OUT / f'usb/{name}.jpg').convert('L').getextrema()
        assert light - dark > 100, name
    assert any((OUT / 'usb/audio.raw').read_bytes()), 'no sound'


def webcam_disk():
    in_order('webcam-disk', 'device 1908:3316', 'disk is write protected', 'start of the disk read, pass 1', 'webcam-disk: the computer looks',
             'read 4096 bytes of the disk in the middle of a frame', 'frame 640x480 of', 'frame 320x240 of', 'microphone: ', 'webcam-disk: over, 9 pictures')


def faster():
    in_order('faster', 'CPU clock 192000000 Hz', 'faster: true, 192 MHz, 133 %', 'CPU clock 144000000 Hz')
    _, pitch = heard('faster')
    assert abs(pitch(1.6, .3) - 440) < 12, f'the note: {pitch(1.6, .3):.0f} Hz, not 440'


bad = 0
for check in screen, keys, sound, photo, print_, files, webcam, webcam_disk, faster:
    name = check.__name__.strip('_').replace('_', '-')
    try:
        assert 'PANIC' not in log(name), 'it panicked'
        check()
        print(f'ok    {name}')
    except (AssertionError, KeyError, OSError) as why:
        print(f'FAIL  {name}: {why!r}')
        bad = 1
sys.exit(bad)
