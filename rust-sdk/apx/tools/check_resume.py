#!/usr/bin/env python3
"""A film paused and resumed in the emulator: does the speaker get the film's own samples?

    check_resume.py make FILM.AVI                  # a film of sound only, each sample telling where it is
    check_resume.py check EMU.wav                  # what vpcemu --wav wrote while it was played

The check follows the DAC's samples from the film's first one: every stretch of sound must be a piece of the film that goes on from
where the one before stopped (up to 1024 samples earlier), to the film's end."""
import struct
import sys

RATE, SAMPLES, CHUNK = 16000, 64000, 1600
film = [(i * 13) % 32749 + 1 for i in range(SAMPLES)]  # never 0, which is silence


def chunk(name, body):
    return name + struct.pack('<I', len(body)) + body + b'\0' * (len(body) & 1)


def make(path):
    avih = struct.pack('<14I', 100000, 0, 0, 0, SAMPLES // CHUNK, 0, 2, 0, 320, 240, 0, 0, 0, 0)
    vids = chunk(b'strh', b'vidsMJPG' + struct.pack('<12I', 0, 0, 0, 1, 10, 0, SAMPLES // CHUNK, 0, 0, 0, 0, 0))
    auds = chunk(b'strh', b'auds' + bytes(16) + struct.pack('<9I', 1, RATE, 0, SAMPLES, 0, 0, 2, 0, 0))
    auds += chunk(b'strf', struct.pack('<HHIIHH', 1, 1, RATE, 2 * RATE, 2, 16))
    hdrl = chunk(b'avih', avih) + chunk(b'LIST', b'strl' + vids) + chunk(b'LIST', b'strl' + auds)
    movi = b''.join(chunk(b'00dc', b'') + chunk(b'01wb', struct.pack(f'<{CHUNK}h', *film[i:i + CHUNK])) for i in range(0, SAMPLES, CHUNK))
    body = b'AVI ' + chunk(b'LIST', b'hdrl' + hdrl) + chunk(b'LIST', b'movi' + movi)
    open(path, 'wb').write(chunk(b'RIFF', body))


def check(path):
    data = open(path, 'rb').read()[44:]
    out = struct.unpack(f'<{len(data) // 2}h', data[:len(data) // 2 * 2])
    at = 0  # the film's samples heard
    i, pieces, problems = 0, 0, []
    while i < len(out) and out[i:i + 32] != tuple(film[:32]):
        i += 1
    while i < len(out) and at < SAMPLES and not problems:
        if not out[i]:  # silence: paused, or the zeros that end the film's last line
            i += 1
            continue
        # where in the film is this? the nearest such place before the one reached
        start = next((s for s in range(min(at, SAMPLES - 1), max(at - 1025, -1), -1) if out[i] == film[s]), None)
        n = 0
        while start is not None and start + n < SAMPLES and i + n < len(out) and out[i + n] == film[start + n]:
            n += 1
        if n < 32:
            problems.append(f'at {i / RATE:.3f} s of the output, after {at} samples of the film: not the film ({list(out[i:i + 4])})')
            break
        at, i, pieces = start + n, i + n, pieces + 1
    if not problems and at < SAMPLES:
        problems.append(f'only {at} of {SAMPLES} samples heard')
    print(f'{pieces} pieces, {at} samples of the film')
    print('problems:', '; '.join(problems) or 'none')


{'make': make, 'check': check}[sys.argv[1]](sys.argv[2])
