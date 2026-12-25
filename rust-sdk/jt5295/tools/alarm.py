"""How soon a program tells the power chip to keep the camera on, and that it leaves the alarm's bits alone, from `vpcemu --wtrace`.
The chip's bytes go through SPR 88ec: 41 16 sets its register 40. The program is entered where _start writes the cache's control (2000)."""
import sys

entry = held = None
sent, supplies = [], []
for line in open(sys.argv[1]):
    t, pc, register, old, value = line.split()[:5]
    t, pc, value = float(t), int(pc, 16), int(value, 16)
    if entry is None and register == '2000' and 0x02000000 <= pc < 0x02001000:
        entry = t
    if entry is None or register != '88ec':
        continue
    sent.append(value)
    if held is None and sent[-2:] == [0x41, 0x16]:
        held = t
    if sent[-2:-1] == [0x59]:
        supplies.append(value)
if entry is None or held is None:
    sys.exit(f'PROBLEM: alarm: entered at {entry}, told to stay on at {held}')
print(f'alarm: the camera stays on {1000 * (held - entry):.2f} ms after the start')
if held - entry > 0.001:
    print('PROBLEM: alarm: that is late')
if not supplies or any(v & 0x21 != 0x21 for v in supplies):
    print(f'PROBLEM: alarm: register 58 written with {supplies}: the alarm is off')
