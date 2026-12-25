# Which of the chip's special registers does the word at 0x100070 change? One step of it between two readings of them, against 0x100058 and 0x100078,
# which change nothing. Then a run through it into the l.rfe of 0x100074: it arrives where SPR 0x40 points only if the word leaves that one alone.
# The registers are those the stock firmware and the ROM read, and the clock, copy and key ones they write; not USB (a0xx) nor the serial port (994x).
import re, sys
from hand import *
import rfe
READ = '''18 20 30 40 50 1800 2000 2800 2804 4800 4804 480c 4814 8000 8004 800c 8010 8040 8048 804c 8050 8080 8100 8108 810c 8110 8340 8344 8348 834c 8350
83c0 83c4 83c8 83cc 8808 880c 8814 8838 8840 8844 8848 884c 8850 8854 8858 885c 8868 886c 8870 8874 8878 887c 8880 88e0 88e4 88ec 8900 8904 8908 890c 8910 8914
8918 891c 8920 8924 8928 892c 8980 898c 8990 89a8 9000 9004 9010 9024 9030 9034 9080 9088 908c 9094 90a0 90a4 90d0 90d4 90dc 90e0 9100 9114 9118 914c 9150
915c 9160 9170 9178 9244 9248 924c 9250 9254 9258 925c 9260 9264 9268 926c 9270 9274 9278 927c 9280 9800 9804 9810 9820 9830 9840 9870 9880 9884 989c 98a8 98ac 98b0 98b4
98c0 98c4 9908 a800 a804 a810 b000 b004 b008 b00c b014 b018 b800 b818 b81c b83c b840 b850 b8b0 c000 c00c c03c c040 c050 c054 c058 c05c c060 c064 c068 c06c
c070 c074 c078 c07c c080 c0b0 c144 c800 c80c c818 c830 c83c c84c c854 c85c c87c d004 d00c d014 d018 d804 d80c d834 d840 d844'''.split()
def snapshot(p): return {int(a, 16): spr(p, int(a, 16)) for a in READ}
def step(p, a, regs):
    rfe.prepare(p.c, apxd.call); spr_write(p, 0x40, rfe.CODE)
    before = snapshot(p); r = p.run(a, regs, period=1, sled=7); after = snapshot(p)
    assert r.vector == 0x50 and r.epc == a + 4, f'{a:#x}: not one step: {r!r}'
    return {n: (before[n], after[n]) for n in before if before[n] != after[n]}, r
if __name__ == '__main__':
    p = probe(); t = p.run(p.selftest, period=12); assert t.vector == 0x50, 'the timer does not work'
    t0 = time.time(); a, b = snapshot(p), snapshot(p)
    print(f'{len(a)} registers in {(time.time() - t0) / 2:.2f} s; changing by themselves:', ' '.join(f'{n:x}' for n in a if a[n] != b[n]), flush=True)
    noise, seen = {n for n in a if a[n] != b[n]}, {}
    d, r = step(p, 0x1001c8, preset()); print('0x1001c8, which writes 9268:', ' '.join(f'{n:x}:{x:x}>{y:x}' for n, (x, y) in d.items()), flush=True)
    assert 0x9268 in d, 'a known write is not seen'
    ours = preset(); other = [0] + [0x02200000 + 0x5550 + 4 * n for n in range(1, 32)]; other[9] = p.back
    for regs in (ours, other):
        for a in (0x100058, 0x100078, 0x100070, 0x100058, 0x100070):
            d, r = step(p, a, regs); seen.setdefault(a, set()).update(d)
            if a == 0x100070: print('0x100070:', ' '.join(f'{n:x}:{x:x}>{y:x}' for n, (x, y) in d.items()) or 'nothing', flush=True); last = d
            else: noise |= set(d)
    print('controls change:', ' '.join(f'{n:x}' for n in sorted(noise)))
    print('changed by 0x100070 and by no control:', ' '.join(f'{n:x}' for n in sorted(seen[0x100070] - noise)) or 'none', flush=True)
    if sys.argv[1:] == ['through']:
        for code, mark in ((0x02240000, 0x5a5a), (0x02180000, 0x777)):
            rfe.CODE, rfe.MARK = code, mark; rfe.prepare(p.c, apxd.call); print(rfe.run(p, 0x100070), flush=True)
    close(p)
