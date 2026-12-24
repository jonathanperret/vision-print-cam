#!/usr/bin/env python3
"""Where does a program hang at its start, when it cannot say over USB? Its calls are made to leave a mark in the on-chip RAM.

    bootmarks.py make NAME.elf NAME-linked.elf OUT.elf   a copy of NAME.elf whose calls (in the start-up functions) go through a
                                                         stub that marks them; nothing else in it moves. OUT.json lists the calls
    bootmarks.py read OUT.elf [--who SESSION]            after the hang and the restart into the stock firmware: go to the BootROM
                                                         loader and say what was marked last (the RAM is only read)
    bootmarks.py stop OUT.elf N STOP.elf                 a copy that goes to the BootROM loader when it comes to call N: the loader
                                                         on the bus says that N was reached. For when the marks do not survive

    bootmarks.py clean IN.elf OUT.elf [--only PART]      a copy that first puts the chip in a known state (every interrupt line masked,
                                                         interrupts off, the data cache written back, emptied and off, the
                                                         instruction cache off), which the start-up code then sets as it likes. PART: irq, dcache or icache

The marks are at 0x3600 and, the same, at 0x7800 of the on-chip RAM: a magic word, the last call, the one before it, how many in
all. Whether they survive the restart and the stock firmware's boot is not known: `read` says so when the magic word is gone.
`make` needs the toolchain's objdump (APX_OBJDUMP, or appotech-sdk/toolchain). Host only; nothing goes to the flash or the card.
"""
import argparse, json, os, re, struct, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import program_file

STUBS = 0x023f8000                  # the launcher's kernel's place: nobody's in a program launched over USB
COPIES = (0x3600, 0x7800)
MAGIC = 0x4d41524b
SAVE = 0x3700
SIZE = 4 * 28
FUNCTIONS = [r'^main$', r'App>::new$', r'Board>::init$', r'App>::look_for_card$', r'livedisk::start$', r'Display>::init$',
             r'sound::init$', r'^apx_usb_init$', r'^apx_usb_set_mode$', r'^apx_display_init$', r'Card>::mount$', r'^apx_storage_mount$',
             r'^apx_sd_init$', r'^apx_audio_init$', r'^apx_buttons_init$']
HELPERS = re.compile(r'^(__|mem|str)')


def word(op, d=0, a=0, imm=0):
    return struct.pack('<I', op << 26 | d << 21 | a << 16 | imm & 0xffff)


def sw(address, register):
    return struct.pack('<I', 0x35 << 26 | (address >> 11 & 31) << 21 | register << 11 | address & 0x7ff)


def jump(at, target):
    return struct.pack('<I', (target - at >> 2) & 0x3ffffff)


def stub(number, at, target):
    r13, r15 = 13, 15
    code = sw(SAVE, r13) + sw(SAVE + 4, r15)
    for copy in COPIES:
        code += word(0x21, r15, 0, copy + 4) + sw(copy + 8, r15)                       # before = last
        code += word(0x27, r13, 0, number) + sw(copy + 4, r13)                         # last = this one
        code += word(0x21, r15, 0, copy + 12) + word(0x27, r15, r15, 1) + sw(copy + 12, r15)
        code += word(0x06, r13, 0, MAGIC >> 16) + word(0x2a, r13, r13, MAGIC) + sw(copy, r13)
    code += word(0x21, r13, 0, SAVE) + word(0x21, r15, 0, SAVE + 4)
    code += jump(at + len(code), target)
    assert len(code) <= SIZE
    return code + struct.pack('<I', 0x15000000) * ((SIZE - len(code)) // 4)


def parts(path):
    blob = Path(path).read_bytes()
    board, build, entry, pieces = program_file.parse(blob)
    flags = struct.unpack_from('<I', blob, 36)[0]
    return build, entry, flags, [[address, bytearray(contents), memory] for address, contents, memory in pieces]


def save(path, build, entry, flags, pieces):
    Path(path).write_bytes(program_file.build(entry, flags, [(a, bytes(c), m, 7) for a, c, m in pieces], build))
    program_file.load(path)


def make(args):
    build, entry, flags, pieces = parts(args.program)
    objdump = os.environ.get('APX_OBJDUMP') or str(ROOT / 'appotech-sdk/toolchain/install/bin/or1k-appotech-elf-objdump')
    listing = subprocess.run([objdump, '-d', '-C', str(args.linked)], capture_output=True, text=True, check=True).stdout
    name, sites, bootrom = '', [], None
    for line in listing.splitlines():
        head = re.match(r'^([0-9a-f]{8}) <(.*)>:$', line)
        if head:
            name = head[2]
            if name == 'apx_bootrom':
                bootrom = int(head[1], 16)
            continue
        call = re.match(r'^\s*([0-9a-f]+):.*\bl\.jal\s+([0-9a-f]+) <(.*)>', line)
        if call and any(re.search(f, name) for f in FUNCTIONS) and not HELPERS.match(call[3]):
            sites.append((int(call[1], 16), int(call[2], 16), name, call[3]))
    assert bootrom, 'no apx_bootrom in the linked file'
    stubs = bytearray()
    for number, (at, target, _, _) in enumerate(sites):
        piece = next(p for p in pieces if p[0] <= at < p[0] + len(p[1]))
        offset = at - piece[0]
        old = struct.unpack_from('<I', piece[1], offset)[0]
        if old >> 26 != 1 or at + 4 * ((old & 0x3ffffff ^ 0x2000000) - 0x2000000) != target:
            sys.exit(f'0x{at:08x}: the linked file is not the one {args.program} was made from')
        here = STUBS + len(stubs)
        piece[1][offset:offset + 4] = struct.pack('<I', 1 << 26 | (here - at >> 2) & 0x3ffffff)
        stubs += stub(number + 1, here, target)
    assert STUBS + len(stubs) <= program_file.RAM_END and all(a + m <= STUBS for a, _, m in pieces)
    pieces.append([STUBS, stubs, len(stubs)])
    save(args.out, build, entry, flags, pieces)
    args.out.with_suffix('.json').write_text(json.dumps(
        {'bootrom': bootrom, 'calls': [[f'0x{a:08x}', caller, callee] for a, _, caller, callee in sites]}, indent=1))
    print(f'{args.out}: {len(sites)} calls marked')


# What `clean` runs before the first instruction: as apx_jump_to_rom (the SDK's runtime.c) leaves the caches. r3..r8 are free there.
PARTS = {
    "irq": """
    l.ori r3,r0,0x4800          /* interrupt lines */
    l.mtspr r3,r0,0
    l.ori r3,r0,0x18            /* status: bits 1, 2 (interrupts) and 14 (our vectors) off */
    l.mfspr r4,r3,0
    l.addi r5,r0,-0x4007
    l.and r4,r4,r5
    l.mtspr r3,r4,0
""",
    "dcache": """
    l.ori r3,r0,0x1800          /* the data cache, if it is on: 4 KB at a time, written back, then dropped */
    l.mfspr r4,r3,0
    l.andi r5,r4,1
    l.sfeqi r5,0
    l.bf 2f
    l.nop
    l.movhi r5,0x0200
    l.movhi r6,0x0240
    l.addi r7,r0,255
1:  l.mtspr r0,r7,0x181c
    l.mtspr r0,r5,0x180c
    l.mtspr r0,r7,0x181c
    l.mtspr r0,r5,0x1814
    l.addi r5,r5,2048
    l.addi r5,r5,2048
    l.sfne r5,r6
    l.bf 1b
    l.nop
    l.addi r5,r0,-2
    l.and r4,r4,r5
    l.mtspr r3,r4,0
2:
""",
    "icache": """
    l.ori r3,r0,0x2000          /* the instruction cache: off, and emptied */
    l.mfspr r4,r3,0
    l.addi r5,r0,-2
    l.and r4,r4,r5
    l.mtspr r3,r4,0
    l.ori r3,r0,0x2008
    l.mtspr r3,r0,0
    l.nop
    l.nop
""",
}
CLEAN_AT = 0x023f7000


def clean(args):
    build, entry, flags, pieces = parts(args.program)
    tools = os.environ.get('APX_OBJDUMP', str(ROOT / 'appotech-sdk/toolchain/install/bin/or1k-appotech-elf-objdump'))[:-len('objdump')]
    with tempfile.TemporaryDirectory() as folder:
        obj, raw = Path(folder) / 'clean.o', Path(folder) / 'clean.bin'
        subprocess.run([tools + 'as', '-o', obj], input='    .nodelay\n' + ''.join(PARTS[part] for part in args.only or PARTS), text=True, check=True)
        subprocess.run([tools + 'objcopy', '-O', 'binary', '-j', '.text', obj, raw], check=True)
        big = raw.read_bytes()                          # the assembler writes big endian words; this chip reads them little endian
    code = b''.join(big[at:at + 4][::-1] for at in range(0, len(big), 4))
    piece = next(p for p in pieces if p[0] <= entry < p[0] + len(p[1]))
    offset = entry - piece[0]
    first = bytes(piece[1][offset:offset + 4])          # l.addi r7,r0,0 in our startup.S: moved to the end of the stub
    code += first
    code += jump(CLEAN_AT + len(code), entry + 4)
    piece[1][offset:offset + 4] = jump(entry, CLEAN_AT)
    assert all(a + m <= CLEAN_AT or a >= CLEAN_AT + len(code) for a, _, m in pieces)
    pieces.append([CLEAN_AT, bytearray(code), len(code)])
    save(args.out, build, entry, flags, sorted(pieces))
    print(f'{args.out}: {" + ".join(args.only or PARTS)} first, then the program')


def calls(path):
    return json.loads(path.with_suffix('.json').read_text())


def describe(listing, number):
    if not 0 < number <= len(listing):
        return f'{number}: no such call'
    at, caller, callee = listing[number - 1]
    return f'{number}: {caller} calls {callee} at {at}'


def stop(args):
    build, entry, flags, pieces = parts(args.marked)
    table = calls(args.marked)
    if not 0 < args.number <= len(table['calls']):
        sys.exit(f'calls 1..{len(table["calls"])}')
    contents = next(c for a, c, _ in pieces if a == STUBS)
    start = (args.number - 1) * SIZE
    # the stub's last word that is not l.nop is its jump
    for at in range(start + SIZE - 4, start, -4):
        if struct.unpack_from('<I', contents, at)[0] != 0x15000000:
            break
    contents[at:at + 4] = jump(STUBS + at, table['bootrom'])
    save(args.out, build, entry, flags, pieces)
    args.out.with_suffix('.json').write_text(json.dumps(table, indent=1))
    print(f'{args.out} goes to the loader at call {describe(table["calls"], args.number)}')


def read(args):
    import camclaim, camusb as U, ramlaunch
    table = calls(args.marked)['calls']
    if not args.who and os.environ.get('CLAUDECODE'):
        sys.exit('say which session: --who "SESSION" (see camclaim.py)')
    other = camclaim.take(args.who or 'owner', 'reading start-up marks (bootmarks.py)')
    if other:
        sys.exit(f'the camera is taken by {camclaim.text(other)}\nnothing was changed on the camera')
    cam = U.Cam()
    try:
        if ramlaunch.from_running_image(cam) or ramlaunch.from_disk_by_scsi(cam):
            pass
        elif '1908:3319' in cam.seen():
            cam.wait_loader(U.reference_rom(), 8)
        else:
            cam.stock_session()
            cam.enter_loader(U.reference_rom())
        for copy in COPIES:
            magic, last, before, count = struct.unpack('<4I', cam.read_all(copy, 16))
            if magic != MAGIC:
                print(f'0x{copy:04x}: no marks (0x{magic:08x})')
                continue
            print(f'0x{copy:04x}: {count} calls marked in all')
            print(f'  last    {describe(table, last)}')
            print(f'  before  {describe(table, before)}')
        for slot in (0x3400, 0x3480):
            print(f'exception record at 0x{slot:04x}: {cam.read_all(slot, 64).hex()}')
    except U.Error as exc:
        sys.exit(f'{exc}')
    finally:
        cam.release()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest='what', required=True)
    p = sub.add_parser('make'); p.add_argument('program', type=Path); p.add_argument('linked', type=Path); p.add_argument('out', type=Path); p.set_defaults(run=make)
    p = sub.add_parser('stop'); p.add_argument('marked', type=Path); p.add_argument('number', type=int); p.add_argument('out', type=Path); p.set_defaults(run=stop)
    p = sub.add_parser('clean'); p.add_argument('program', type=Path); p.add_argument('out', type=Path); p.add_argument('--only', action='append', choices=list(PARTS), help='that part alone (may be repeated)'); p.set_defaults(run=clean)
    p = sub.add_parser('read'); p.add_argument('marked', type=Path); p.add_argument('--who', default=''); p.set_defaults(run=read)
    p = sub.add_parser('list'); p.add_argument('marked', type=Path)
    p.set_defaults(run=lambda a: print('\n'.join(describe(calls(a.marked)['calls'], n + 1) for n in range(len(calls(a.marked)['calls'])))))
    args = parser.parse_args()
    args.run(args)


if __name__ == '__main__':
    main()
