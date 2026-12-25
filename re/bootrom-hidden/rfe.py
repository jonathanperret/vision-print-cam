# Is 0x100054 an l.rfe? SPR 0x40 is pointed at a routine in RAM that leaves 0x1234 in r11 and returns: an l.rfe comes back with it.
#   python rfe.py control        an l.rfe of ours, in RAM
#   python rfe.py word           the control, then 0x100054
import struct, sys
CODE, MARK = 0x02200000, 0x1234
def prepare(c, call):
    # routine: l.ori r11,r0,MARK; l.jr r9.  at +0x10: l.rfe; then l.ori r11,r0,0x999; l.jr r9, should l.rfe do nothing
    c.write(CODE, struct.pack('<7I', 0xa9600000 | MARK, 0x44004800, 0x15000000, 0x15000000, 0x24000000, 0xa9600999, 0x44004800), raw=True)
    got = call(c, CODE)          # also puts what was just written from the data cache into the RAM
    assert got == MARK, hex(got)
def run(p, target):
    p.c.write(0x40, CODE.to_bytes(4, 'little'), space=2, width=4)
    at = int.from_bytes(p.c.read(0x40, 4, space=2, width=4), 'little')
    assert at == CODE, f'SPR 0x40 did not keep the address: {at:#x}'
    r = p.run(target, period=2000)
    return f'{target:#x}: vector {r.vector:x}, stopped at {r.epc:#x}, r11 {r.regs[11]:#x}: ' + ('went where SPR 0x40 points' if r.regs[11] == MARK else 'did not go there')
if __name__ == '__main__':
    from hand import *
    p = probe(); t = p.run(p.selftest, period=12)
    assert t.vector == 0x50, 'the probe\'s timer does not work'
    prepare(p.c, apxd.call); print(run(p, CODE + 0x10), flush=True)
    if sys.argv[1] == 'word':
        try: print(run(p, 0x100054), flush=True)
        except BaseException as e: print('0x100054: no answer,', repr(e)[:100], flush=True)
    close(p)
