#!/usr/bin/env python3
"""The boot hook's flash image, made from this camera's stock dump. Host only; nothing here talks to a camera.

    python3 pack_hook.py stock-h DUMP stock.h            what the hook needs to load the stock application as the BootROM does
    python3 pack_hook.py image DUMP HOOK.bin OUT.bin     DUMP with the hook at 0x1fa000 and sector 0 pointing at it (+ OUT.bin.json)

The changes, all checked against the expected stock bytes first (any surprise: refuse):
  - flash 0x1fa000.. : the hook (HOOK.bin, at most 24 KiB), where the stock dump holds 0xff: the photo album area this firmware
    never writes (its album has room for no photo here, and the routine that would store one, 0x02037458, is never called);
  - header +0x20 load address 0x02000000 -> 0x02180000, +0x24 start sector 0x11 -> 0xfd0, +0x28 sector count 0x3e2 -> the hook's;
  - bootstrap call at flash 0x528 (l.movhi r2 / l.ori r2 of the application entry) 0x02000418 -> the hook's entry 0x02180000.
Everything else stays byte for byte. Sector 0 holds the last three; write it last.
"""
import hashlib, json, struct, sys
from pathlib import Path

DUMP_SHA256 = '10a80f9b'          # dumps/stock-flash.bin starts so (AGENTS.md: 10a80f9b…987c)
HOOK_FLASH, HOOK_ROOM, HOOK_BASE = 0x1fa000, 0x6000, 0x02180000
STOCK = dict(load=0x02000000, sector=0x11, count=0x3e2, entry=0x02000418)
CALL = 0x528                      # l.movhi r2,hi / l.ori r2,r2,lo then l.jalr r2 (bootstrap at SRAM 0x328)


def stock_fields(d: bytes) -> dict:
    if len(d) != 0x200000 or d[4:8] != b'BLDR':
        raise SystemExit('not this camera\'s 2 MiB flash image')
    load, sector, count = struct.unpack_from('<III', d, 0x20)
    hi, lo = struct.unpack_from('<II', d, CALL)
    if hi >> 16 != 0x1840 or lo >> 16 != 0xa842:
        raise SystemExit(f'flash 0x{CALL:x} is not the expected l.movhi r2 / l.ori r2 pair')
    entry = (hi & 0xffff) << 16 | (lo & 0xffff)
    got = dict(load=load, sector=sector, count=count, entry=entry)
    if got != STOCK:
        raise SystemExit(f'stock header differs from the reviewed one: {got} (expected {STOCK})')
    return got


def stock_h(dump: Path, out: Path):
    d = dump.read_bytes()
    if not hashlib.sha256(d).hexdigest().startswith(DUMP_SHA256):
        raise SystemExit('not dumps/stock-flash.bin')
    s = stock_fields(d)
    out.write_text('/* Made by pack_hook.py from dumps/stock-flash.bin: how the BootROM loads and enters the stock application. */\n'
                   f'#define STOCK_FLASH_OFFSET 0x{s["sector"] * 512:x}u\n#define STOCK_LOAD_ADDRESS 0x{s["load"]:08x}u\n'
                   f'#define STOCK_LOAD_BYTES 0x{s["count"] * 512:x}u\n#define STOCK_ENTRY 0x{s["entry"]:08x}u\n')


def image(dump: Path, hook: Path, out: Path):
    d = bytearray(dump.read_bytes())
    original = bytes(d)
    if not hashlib.sha256(original).hexdigest().startswith(DUMP_SHA256):
        raise SystemExit('not dumps/stock-flash.bin')
    stock_fields(original)
    h = hook.read_bytes()
    size = (len(h) + 511) & ~511
    if size > HOOK_ROOM:
        raise SystemExit(f'hook is {len(h)} bytes, the room is {HOOK_ROOM}')
    if any(b != 0xff for b in original[HOOK_FLASH:HOOK_FLASH + HOOK_ROOM]):
        raise SystemExit('flash 0x1fa000..0x1fffff is not erased in this dump')
    d[HOOK_FLASH:HOOK_FLASH + len(h)] = h
    struct.pack_into('<III', d, 0x20, HOOK_BASE, HOOK_FLASH // 512, size // 512)
    struct.pack_into('<II', d, CALL, 0x18400000 | HOOK_BASE >> 16, 0xa8420000 | HOOK_BASE & 0xffff)
    changed = [i for i in range(len(d)) if d[i] != original[i]]
    sectors = sorted({i & ~0xfff for i in changed})
    assert all(i < 0x1000 or HOOK_FLASH <= i < HOOK_FLASH + HOOK_ROOM for i in changed)
    out.write_bytes(d)
    report = {'image_sha256': hashlib.sha256(d).hexdigest(), 'original_sha256': hashlib.sha256(original).hexdigest(),
              'hook_bytes': len(h), 'hook_sha256': hashlib.sha256(h).hexdigest(), 'hook_flash': HOOK_FLASH, 'hook_base': HOOK_BASE,
              'load_sectors': size // 512, 'changed_bytes': len(changed), 'changed_sectors': [hex(s) for s in sectors],
              'write_order': [hex(s) for s in sectors if s] + ['0x0'],
              'header_before': original[0x20:0x2c].hex(), 'header_after': bytes(d[0x20:0x2c]).hex(),
              'call_before': original[CALL:CALL + 8].hex(), 'call_after': bytes(d[CALL:CALL + 8]).hex()}
    Path(str(out) + '.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    a = sys.argv[1:]
    if len(a) == 3 and a[0] == 'stock-h': stock_h(Path(a[1]), Path(a[2]))
    elif len(a) == 4 and a[0] == 'image': image(Path(a[1]), Path(a[2]), Path(a[3]))
    else: sys.exit(__doc__)
