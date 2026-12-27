"""That a program started cold holds the print head off before anything else: the strobe's pin (PA9), then the head's supply (PB6), made outputs at low level,
both before the program touches the analog supplies (SPR 8868). From `vpcemu --wtrace`; the code is chip_set_up in src/cold.rs, the registers those of src/gpio.rs.
The program is entered where _start writes the cache's control (2000); what the BootROM and the bootstrap wrote before counts for the levels."""
import sys

INPUT, FORCE_HIGH, FORCE_LOW, GPIO = 0x40, 0x1c0, 0x200, 0x380      # from the bank's level register
PINS = {'strobe PA9': (0x8000, 1 << 9), 'supply PB6': (0x8004, 1 << 6)}
now, taken, entered, bad = {}, [], False, []


def low(level, bit):
    return now.get(level + GPIO, 0) & bit and not any(now.get(level + kind, 0) & bit for kind in (0, INPUT, FORCE_HIGH, FORCE_LOW))


for line in open(sys.argv[1]):
    t, pc, register, old, value = (int(x, 16) if n else float(x) for n, x in enumerate(line.split()[:5]))
    entered = entered or register == 0x2000 and 0x02000000 <= pc < 0x02001000
    if entered and register == 0x8868:
        break
    now[register] = value
    for name, (level, bit) in PINS.items():
        if now.get(level, 0) & bit and now.get(level + GPIO, 0) & bit:
            bad.append(f'{name} high at {t:.6f} s')
        if entered and register == level + GPIO and value & bit and name not in taken:
            taken.append(name)
else:
    bad.append('the program never came to its supplies')
bad += [f'{name} is not a low output' for name, (level, bit) in PINS.items() if not low(level, bit)]
if not bad and taken != list(PINS):
    bad.append(f'in this order: {", ".join(taken)}')
print('PROBLEM: pins: before the supplies, ' + '; '.join(bad) if bad else 'pins: the print head is held off, the strobe first, before the supplies')
