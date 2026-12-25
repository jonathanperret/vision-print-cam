# Is bit 15 of 0x8878, which the BootROM's start-up clears once (0x103cd8), what hides the first KiB? Set again, then the KiB's own load tried.
from inside import *
p = start('Bit 15 of 0x8878, then loads of the hidden KiB')
before = spr(p, 0x8878); print(f'0x8878 {before:08x}, 0x8808 {spr(p, 0x8808):08x}', flush=True)
print('before: 0x100000 ->', load(p, 0x100000), ' control 0x104870 ->', hex(load(p, 0x104870)[0]), flush=True)
spr_write(p, 0x8878, before | 0x8000)
after = spr(p, 0x8878); print(f'0x8878 written {before | 0x8000:08x}, reads {after:08x}', flush=True)
print('after: ', [(hex(a), load(p, a)) for a in (0x100000, 0x100054, 0x100080)], ' control ->', hex(load(p, 0x104870)[0]), flush=True)
spr_write(p, 0x8878, before); print(f'put back: {spr(p, 0x8878):08x}', flush=True)
close(p)
