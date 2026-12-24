#!/usr/bin/env python3
"""A film paused, resumed and gone through in the emulator: does the speaker get the film's own samples, at the right places?

    check_resume.py make FILM.AVI [SECONDS [cut]]  # a film whose sound tells where it is, sample by sample, and whose pictures
                                                   # are grey, the lighter the later; `cut`: as a recording cut off, no index
    check_resume.py check EMU.wav [LOG]            # what vpcemu --wav wrote while it was played; after `seek`s, LOG says where to
    check_resume.py picture SHOT.png FRAME         # the screen shows that frame

`check` follows the DAC's samples from the film's first one: every stretch of sound must be a piece of the film that goes on from
where the one before stopped (up to 1024 samples earlier), or that starts where the log says the film was taken to; to the film's
end, and from every place the log names."""
import re
import struct
import sys
import zlib

RATE, CHUNK, WIDTH, HEIGHT = 16000, 1600, 320, 240
MOVI = []  # filled by film()


def sample(i):
    return (i * 13) % 32749 + 1  # never 0, which is silence


def luma(frame):
    return 30 + frame % 200


def picture(level):
    """A baseline 4:2:0 JPEG, all grey: of each block only the mean, in Huffman tables of our own."""
    def segment(marker, body):
        return struct.pack('>BBH', 0xff, marker, len(body) + 2) + body
    head = b'\xff\xd8' + segment(0xdb, b'\0' + bytes([8] * 64)) + segment(
        0xc0, struct.pack('>BHHB', 8, HEIGHT, WIDTH, 3) + bytes([1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0]))
    # DC: the sizes 0..11, four bits each; AC: only the end of the block, one bit
    head += segment(0xc4, b'\0' + bytes([0, 0, 0, 12] + [0] * 12) + bytes(range(12)) + b'\x10' + bytes([1] + [0] * 15) + b'\0')
    head += segment(0xda, bytes([3, 1, 0, 2, 0, 3, 0, 0, 63, 0]))
    bits, last = [], [0, 0, 0]
    dc = [level - 128, 0, 0]  # a mean of 8 times as much, over a quantiser of 8
    for _ in range((WIDTH // 16) * (HEIGHT // 16)):
        for component in (0, 0, 0, 0, 1, 2):
            d = dc[component] - last[component]
            last[component] = dc[component]
            size = abs(d).bit_length()
            bits.append(f'{size:04b}' + (f'{d if d > 0 else d + (1 << size) - 1:0{size}b}' if size else '') + '0')
    text = ''.join(bits)
    text += '1' * (-len(text) % 8)
    scan = int(text, 2).to_bytes(len(text) // 8, 'big').replace(b'\xff', b'\xff\0')
    return head + scan + b'\xff\xd9'


def chunk(name, body):
    return name + struct.pack('<I', len(body)) + body + b'\0' * (len(body) & 1)


def make(path, seconds='4', cut=None):
    samples, frames = int(seconds) * RATE, int(seconds) * RATE // CHUNK
    avih = struct.pack('<14I', 100000, 0, 0, 0, 0 if cut else frames, 0, 2, 0, WIDTH, HEIGHT, 0, 0, 0, 0)
    vids = chunk(b'strh', b'vidsMJPG' + struct.pack('<12I', 0, 0, 0, 1, 10, 0, 0 if cut else frames, 0, 0, 0, 0, 0))
    auds = chunk(b'strh', b'auds' + bytes(16) + struct.pack('<9I', 1, RATE, 0, samples, 0, 0, 2, 0, 0))
    auds += chunk(b'strf', struct.pack('<HHIIHH', 1, 1, RATE, 2 * RATE, 2, 16))
    hdrl = chunk(b'avih', avih) + chunk(b'LIST', b'strl' + vids) + chunk(b'LIST', b'strl' + auds)
    movi, index = b'', b''
    for f in range(frames):
        sound = struct.pack(f'<{CHUNK}h', *map(sample, range(f * CHUNK, (f + 1) * CHUNK)))
        for name, body in ((b'00dc', picture(luma(f))), (b'01wb', sound)):
            index += name + struct.pack('<III', 0x10, 4 + len(movi), len(body))
            movi += chunk(name, body)
    listed = chunk(b'LIST', b'movi' + movi)
    if cut:
        listed = listed[:4] + bytes(4) + listed[8:-5000]  # the last chunk is not whole
    body = b'AVI ' + chunk(b'LIST', b'hdrl' + hdrl) + listed + (b'' if cut else chunk(b'idx1', index))
    open(path, 'wb').write(chunk(b'RIFF', body))


def check(path, log=None):
    data = open(path, 'rb').read()[44:]
    out = struct.unpack(f'<{len(data) // 2}h', data[:len(data) // 2 * 2])
    places = [] if log is None else [int(ms) * RATE // 1000 for ms in re.findall(r'film at (\d+) ms(?!, paused)', open(log, errors='replace').read())]
    paused = [] if log is None else [int(ms) * RATE // 1000 for ms in re.findall(r'film at (\d+) ms, paused', open(log, errors='replace').read())]
    end = None
    if log is None:
        end = 4 * RATE
    else:
        length = re.search(r'playing .*: (\d+) ms, (\d+) ms long', open(log, errors='replace').read())
        end = int(length[2]) * RATE // 1000 if length else 0
    at, i, pieces, heard, problems = 0, 0, 0, set(), []
    while i < len(out) and list(out[i:i + 32]) != [sample(k) for k in range(32)]:
        i += 1
    while i < len(out) and not problems and (at < end or places):
        if not out[i]:  # silence: paused, or the zeros that end the film's last line
            i += 1
            continue
        start = next((s for s in places + paused if out[i] == sample(s)), None)
        if start is None:  # going on: the nearest such place before the one reached
            start = next((s for s in range(min(at, end - 1), max(at - 1025, -1), -1) if out[i] == sample(s)), None)
        n = 0
        while start is not None and start + n < end and i + n < len(out) and out[i + n] == sample(start + n):
            n += 1
        if n < 32:
            if at >= end:
                break  # the keys' own sounds, after the film
            problems.append(f'at {i / RATE:.3f} s of the output, after {at} samples of the film: not the film ({list(out[i:i + 4])})')
            break
        heard.add(start)
        at, i, pieces = start + n, i + n, pieces + 1
    # a film cut off has no sound for its last picture
    last = end - CHUNK if log else end
    # (unless the film was taken past its sound's end)
    if not problems and at < last and not any(s >= last for s in places):
        problems.append(f'only {at} of {end} samples heard')
    missing = [s * 1000 // RATE for s in places if s not in heard and s < last]
    if not problems and missing:
        problems.append(f'no sound from {missing} ms')
    print(f'{pieces} pieces, up to sample {at}, from {sorted(heard & set(places + paused))}')
    print('problems:', '; '.join(problems) or 'none')


def shows(path, frame):
    data = open(path, 'rb').read()
    at, idat = 8, b''
    while at < len(data):
        n = struct.unpack('>I', data[at:at + 4])[0]
        if data[at + 4:at + 8] == b'IHDR':
            width, _, depth, colour = struct.unpack('>IIBB', data[at + 8:at + 18])
        if data[at + 4:at + 8] == b'IDAT':
            idat += data[at + 8:at + 8 + n]
        at += n + 12
    raw = zlib.decompress(idat)
    step = {2: 3, 6: 4}[colour]
    row = 120 * (1 + width * step)
    assert depth == 8 and raw[row] == 0, 'a PNG this does not read'
    got = raw[row + 1 + 160 * step + 1]  # green, in the middle
    want = luma(int(frame))
    print('problems:', 'none' if abs(got - want) <= 4 else f'grey {got} where frame {frame} has {want}')


{'make': make, 'check': check, 'picture': shows}[sys.argv[1]](*sys.argv[2:])
