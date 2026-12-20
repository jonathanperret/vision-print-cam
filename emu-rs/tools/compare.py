#!/usr/bin/env python3
"""Compare two output folders of tools/run-session.sh (two runs of the Rust emulator, native or not), or one folder
with the reference recorded from the C emulator before it was retired (tools/doom-session.ref): screenshots pixel
by pixel (sha256 of the pixels for the reference), the WAV sample by sample, and the stderr text (UART console with
its emulated timestamps, emulator log lines, trace lines) after removing what legitimately differs (program name,
paths, host timing).
    tools/compare.py DIR_A DIR_B          two folders
    tools/compare.py REF.ref DIR          a recorded reference against a folder
    tools/compare.py --record DIR > REF   record a folder as a reference
Standard library only."""
import hashlib, re, struct, sys, zlib
from pathlib import Path

def png_pixels(path):
    data = Path(path).read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    pos, idat, size = 8, b"", None
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            w, h, depth, colour = struct.unpack(">IIBB", body[:10]); assert (depth, colour) == (8, 2); size = (w, h)
        elif kind == b"IDAT":
            idat += body
        pos += 12 + length
    raw, (w, h) = zlib.decompress(idat), size
    rows = []
    for y in range(h):
        row = raw[y * (w * 3 + 1):(y + 1) * (w * 3 + 1)]
        assert row[0] == 0, "only filter 0 is expected"
        rows.append(row[1:])
    return size, b"".join(rows)

def wav_samples(path):
    data = Path(path).read_bytes()
    return data[:44], data[44:]

def normal(text):
    out = []
    for line in text.splitlines():
        line = re.sub(r"^vpcemu(-rs)?: ", "vpcemu: ", line)
        line = re.sub(r"in [0-9.]+ s \([0-9.]+x\)", "in N s (Nx)", line)
        line = re.sub(r"(\[shot[^\]]*\] ).*/", r"\1", line)
        line = re.sub(r"^  WAD .* (\d+ bytes at)", r"  WAD \1", line)
        if line.startswith("launching ") or "bytes read from the BootROM area" in line or "[trace-wasm]" in line:
            continue
        out.append(line)
    return out


def summary(d):
    """what a folder holds, in the form of a reference: one line per screenshot, one for the WAV, then the stderr lines"""
    d = Path(d)
    out = []
    for name in sorted(p.name for p in d.glob("shot-*.png")):
        size, px = png_pixels(d / name)
        out.append(f"shot {name} {size[0]}x{size[1]} {len({px[i:i + 3] for i in range(0, len(px), 3)})} {hashlib.sha256(px).hexdigest()}")
    h, w = wav_samples(d / "doom.wav")
    loud = sum(1 for i in range(0, len(w), 2) if w[i:i + 2] != b"\0\0")
    out.append(f"wav {len(w) // 2} {loud} {hashlib.sha256(h).hexdigest()} {hashlib.sha256(w).hexdigest()}")
    return out, normal((d / "stderr.txt").read_text(errors="replace"))

if sys.argv[1] == "--record":
    head, lines = summary(sys.argv[2])
    print("\n".join(head + ["stderr"] + lines))
    sys.exit(0)
if Path(sys.argv[1]).is_file():
    ref = Path(sys.argv[1]).read_text().split("\n")
    if ref and ref[-1] == "": ref.pop()
    k = ref.index("stderr")
    head_a, la = ref[:k], ref[k + 1:]
    head_b, lb = summary(sys.argv[2])
    bad = 0
    for x, y in zip(head_a, head_b):
        name = x.split()[1] if x.startswith("shot") else "doom.wav"
        print(f"{name}: {'identical' if x == y else 'DIFFERS: ' + x + ' / ' + y}")
        bad += x != y
    if len(head_a) != len(head_b):
        print("different sets of screenshots"); bad += 1
    kinds = {k: sum(1 for l in la if l.startswith(k)) for k in ("[uart", "[emu", "[trace", "[shot")}
    if la == lb:
        print(f"stderr: {len(la)} lines identical ({kinds})")
    else:
        bad += 1
        print(f"stderr DIFFERS: {len(la)} and {len(lb)} lines")
        for i, (x, y) in enumerate(zip(la, lb)):
            if x != y:
                print(f"  first difference at line {i + 1}:\n   {x}\n   {y}"); break
    print("RESULT:", "all identical" if not bad else f"{bad} DIFFERENCES")
    sys.exit(1 if bad else 0)

a, b = Path(sys.argv[1]), Path(sys.argv[2])
bad = 0
shots = sorted(p.name for p in a.glob("shot-*.png"))
assert shots and shots == sorted(p.name for p in b.glob("shot-*.png")), "different sets of screenshots"
for name in shots:
    (sa, pa), (sb, pb) = png_pixels(a / name), png_pixels(b / name)
    different = sum(1 for i in range(0, len(pa), 3) if pa[i:i + 3] != pb[i:i + 3]) if sa == sb else -1
    colours = len({pa[i:i + 3] for i in range(0, len(pa), 3)})
    print(f"{name}: {sa[0]}x{sa[1]}, {colours} colours, {'identical' if different == 0 else f'{different} PIXELS DIFFER'}")
    bad += different != 0
(ha, wa), (hb, wb) = wav_samples(a / "doom.wav"), wav_samples(b / "doom.wav")
loud = sum(1 for i in range(0, len(wa), 2) if wa[i:i + 2] != b"\0\0")
print(f"doom.wav: {len(wa) // 2} and {len(wb) // 2} samples ({loud} non-zero), headers {'identical' if ha == hb else 'DIFFER'}, samples {'identical' if wa == wb else 'DIFFER'}")
bad += ha != hb or wa != wb
la, lb = normal((a / "stderr.txt").read_text(errors="replace")), normal((b / "stderr.txt").read_text(errors="replace"))
if sum(l.startswith("[trace") for l in la) == 0 or sum(l.startswith("[trace") for l in lb) == 0:
    if any(l.startswith("[trace") for l in la + lb):
        print("note: only one side has [trace] lines (vpcemu-rs prints them with --trace): they are left out")
    la, lb = [l for l in la if not l.startswith("[trace")], [l for l in lb if not l.startswith("[trace")]
kinds = {k: sum(1 for l in la if l.startswith(k)) for k in ("[uart", "[emu", "[trace", "[shot")}
if la == lb:
    print(f"stderr: {len(la)} lines identical ({kinds})")
else:
    bad += 1
    print(f"stderr DIFFERS: {len(la)} and {len(lb)} lines")
    for i, (x, y) in enumerate(zip(la, lb)):
        if x != y:
            print(f"  first difference at line {i + 1}:\n   {x}\n   {y}"); break
for line in la:
    if line.startswith("[trace"):
        print("  " + line)
print("RESULT:", "all identical" if not bad else f"{bad} DIFFERENCES")
sys.exit(1 if bad else 0)
