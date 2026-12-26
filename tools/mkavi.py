#!/usr/bin/env python3
"""Make the test videos of ../re/video-parser.md:  python3 mkavi.py OUTDIR [NAME...]     (needs Pillow)

Motion JPEG 320 x 240, 10 frames per second, 16-bit mono sound at 8 kHz. All filler is the letter A: no file carries a program.
  ok      valid, idx1 index            odmlok  valid, OpenDML index
  neg     a JUNK chunk of size -8 in the header (no overflow: the parser loops)
  frame   frame 3 is 1.1 MiB           frame0  the same for frame 0, read as soon as the Play Back page opens
  stack   frame 0 reaches from its buffer to 16 bytes below the end of RAM, over the stack
  audio   the first sound chunk is 128 KiB
  odml    the video index chunk is 128 KiB
  sos     frame 0 names a colour component 0xfe
  dht     frame 0 has a Huffman table of 4080 symbols
On a card the file must be VIDEO/MOV00001.AVI (MOV and five digits)."""
import io
import struct
import sys
from pathlib import Path

W, H, FRAMES = 320, 240, 30
FRAME_BUFFER, RAM_END = 0x02151e00, 0x02400000  # the first frame buffer, as allocated in the emulator
NAMES = ('ok', 'odmlok', 'neg', 'frame', 'frame0', 'stack', 'audio', 'odml', 'sos', 'dht')


def picture(i):
    from PIL import Image, ImageDraw          # lazy: avi() and the helpers below need no Pillow
    im = Image.new('RGB', (W, H), (30, 60, 160))
    ImageDraw.Draw(im).rectangle((10 * i, 60, 10 * i + 60, 160), fill=(230, 40, 40))
    b = io.BytesIO()
    im.save(b, 'JPEG', quality=70, subsampling=2)
    return b.getvalue()


def chunk(tag, body):
    return tag + struct.pack('<I', len(body)) + body + b'\0' * (len(body) & 1)


def lst(tag, body):
    return chunk(b'LIST', tag + body)


def stream(video, super_index):
    if video:
        h = b'vidsMJPG' + struct.pack('<IHH8I4h', 0, 0, 0, 0, 1, 10, 0, FRAMES, 65536, 0, 0, 0, 0, W, H)
        f = struct.pack('<IiiHH4sIiiII', 40, W, H, 1, 24, b'MJPG', W * H * 3, 0, 0, 0, 0)
    else:
        h = b'auds\0\0\0\0' + struct.pack('<IHH8I4h', 0, 0, 0, 0, 2, 16000, 0, FRAMES * 800, 8192, 0, 2, 0, 0, 0, 0)
        f = struct.pack('<HHIIHH', 1, 1, 8000, 16000, 2, 16)
    return lst(b'strl', chunk(b'strh', h) + chunk(b'strf', f) + super_index)


def avi(frames, sounds, odml=False, index_filler=0):
    """index_filler: bytes added to the video index chunk (OpenDML only)."""
    def build(entries):
        def sup(tag, e):
            return chunk(b'indx', struct.pack('<HBBI4s3I', 4, 0, 0, 1, tag, 0, 0, 0) + struct.pack('<QII', *e)) if odml else b''
        head = struct.pack('<14I', 100000, 0, 0, 0x10, FRAMES, 0, 2, 65536, W, H, 0, 0, 0, 0)
        hdr = lst(b'hdrl', chunk(b'avih', head) + stream(True, sup(b'00dc', entries[0])) + stream(False, sup(b'01wb', entries[1])))
        movi = 12 + len(hdr) + 8  # file offset of the word 'movi'; the idx1 offsets count from it
        body, idx, where = b'', b'', {b'00dc': [], b'01wb': []}
        for pair in zip(frames, sounds):
            for tag, data in zip((b'00dc', b'01wb'), pair):
                off = 4 + len(body)
                idx += tag + struct.pack('<III', 0x10, off, len(data))
                where[tag].append((off + 8, len(data)))
                body += chunk(tag, data)
        found = []
        if odml:
            for tag, extra in ((b'00dc', index_filler), (b'01wb', 0)):
                e = where[tag]
                c = chunk(b'ix' + tag[:2], struct.pack('<HBBI4sQI', 2, 0, 1, len(e), tag, movi, 0)
                          + b''.join(struct.pack('<II', *x) for x in e) + b'A' * extra)
                found.append((movi + 4 + len(body), len(c), len(e)))
                body += c
        rest = hdr + lst(b'movi', body) + (b'' if odml else chunk(b'idx1', idx))
        return b'RIFF' + struct.pack('<I', len(rest) + 4) + b'AVI ' + rest, found
    data, found = build([(0, 0, 0)] * 2)
    return build(found)[0] if odml else data


def make(name):
    frames, sounds = [picture(i % 25) for i in range(FRAMES)], [bytes(1600)] * FRAMES
    first = frames[0]
    if name in ('frame', 'frame0'):
        frames[3 if name == 'frame' else 0] += b'A' * 0x120000
    elif name == 'stack':
        frames[0] += b'A' * (RAM_END - FRAME_BUFFER - 8 - 16 - len(first))  # 8: the chunk header is read too
    elif name == 'audio':
        sounds[0] = b'A' * 0x20000
    elif name == 'sos':
        b = bytearray(first)
        b[b.index(b'\xff\xda') + 9] = 0xfe  # the third component's id
        frames[0] = bytes(b)
    elif name == 'dht':
        table = b'\x11' + b'\xff' * 16 + b'A' * 4080
        frames[0] = first[:2] + b'\xff\xc4' + struct.pack('>H', len(table) + 2) + table + first[2:]
    data = avi(frames, sounds, name.startswith('odml'), 0x20000 if name == 'odml' else 0)
    if name == 'neg':
        at = data.index(b'LIST', data.index(b'avih'))
        data = data[:at] + b'JUNK' + struct.pack('<i', -8) + data[at:]
    return data


if __name__ == '__main__':
    if len(sys.argv) < 2 or set(sys.argv[2:]) - set(NAMES):
        sys.exit(__doc__)
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for n in sys.argv[2:] or NAMES:
        d = make(n)
        (out / f'{n}.avi').write_bytes(d)
        print(f'{n}.avi {len(d)} bytes')
