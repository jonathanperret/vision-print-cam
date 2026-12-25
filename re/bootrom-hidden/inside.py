# Does a load made by the hidden KiB's own code see it? The word at 0x100088 is l.lwz r3,4(r3): entered with r3 = A - 4 and stopped one instruction
# later, r3 holds what it read at A. Loads from everywhere else give zeros. Only loads: nothing at A is executed.
#   python inside.py            the controls and the words not known; the whole KiB if they show anything
import json, struct, sys
from hand import *
LOAD = 0x100088
def load(p, a):
    r = preset(0); r[3] = a - 4
    for k in range(32):                         # as hand.steps: one instruction more each time
        x = p.run(LOAD, list(r), period=1 + k // 8, sled=7 - k % 8)
        if x.vector != 0x50: return None, f'{x.vector:x}@{x.epc:x}'
        if x.epc in (LOAD + 4, LOAD + 8): return x.regs[3], f'{x.epc:x}'
        if x.epc != LOAD and x.epc >> 20 != 0x20 and x.epc > 0x4000: return None, f'50@{x.epc:x}'
    return None, 'never got past the load'
if __name__ == '__main__':
    rom = open(M + '/dumps/bootrom.bin', 'rb').read()
    p = start('Loads of the BootROM\'s first KiB from its own code')
    good = True
    for a in (0x104870, 0x106230, 0x100400):    # words that can be read from anywhere
        v, how = load(p, a); want = struct.unpack_from('<I', rom, a - 0x100000)[0]
        print(f'control {a:x}: {v if v is None else hex(v)} (dump {want:#x}) {how}', flush=True); good &= v == want
    if not good: close(p); raise SystemExit('the controls are wrong: nothing concluded')
    jump = 0x25e4 >> 2                          # 0x100000 is l.j 0x1025e4
    seen = {}
    for a in (0x100000, 0x100054, 0x100058, 0x10006c, 0x100070, 0x100074, 0x100078, 0x100080):
        seen[a], how = load(p, a); print(f'{a:x}: {seen[a] if seen[a] is None else format(seen[a], "08x")} {how}', flush=True)
    print('0x100000 as worked out:', seen[0x100000] == jump, flush=True)
    if any(seen.values()):
        whole = [load(p, a)[0] for a in range(0x100000, 0x100400, 4)]
        json.dump(whole, open('inside.json', 'w')); print('all 256 words in inside.json,', sum(v is None for v in whole), 'missing', flush=True)
    close(p)
