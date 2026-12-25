#!/usr/bin/env python3
"""The debug link's operation 16, "call" (src/usb/debug.rs), in the emulator, asked as tools/apxd.py asks it on the camera.
    python3 check_call.py VPCEMU PROGRAM.elf"""
import struct, subprocess, sys

JR = 0x44004800                                     # l.jr r9
ADD, SUB = 0xe1632000, 0xe1632002                   # l.add / l.sub r11, r3, r4
MFSPR = 0xb5630000                                  # l.mfspr r11, r3, 0
emu = subprocess.Popen([sys.argv[1], sys.argv[2], '--usb', '/tmp/check-call' if len(sys.argv) < 4 else sys.argv[3], '--usb-pipe', '--seconds', '30'],
                       stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
problems = 0


def ask(operation, width, address, payload, raw=0):
    emu.stdin.write((struct.pack('<4s4B4I', b'APXD', 1, operation, 0, width | raw, 7, address, len(payload), 0) + payload).hex() + '\n')
    emu.stdin.flush()
    for line in emu.stdout:
        if line.startswith('@R '):
            answer = bytes.fromhex(line[3:])
            return struct.unpack_from('<I', answer, 20)[0], answer[24:]
    return None, b''


def words(*w):
    return struct.pack(f'<{len(w)}I', *w)


def expect(name, got, wanted):
    global problems
    if got != wanted:
        problems += 1
        print(f'PROBLEM: call: {name}: {got}, not {wanted}')


v = words(1000, 58, 0, 0, 0, 0)
expect('a routine sent along', ask(16, 4, 0, v + words(ADD, JR)), (0, words(1058)))
expect('another in its place', ask(16, 4, 0, v + words(SUB, JR)), (0, words(942)))
expect('a register of the chip', ask(16, 4, 0, words(0x18, 0, 0, 0, 0, 0) + words(MFSPR, JR))[0], 0)
for code, result in ((ADD, 1058), (SUB, 942)):
    expect('a routine written', ask(2, 4, 0x02380000, words(code, JR), 0x80), (0, b''))
    expect('and called', ask(16, 4, 0x02380000, v), (0, words(result)))
expect('no routine', ask(16, 4, 0, v), (1, b''))
expect('an address and a routine', ask(16, 4, 0x02380000, v + words(ADD, JR)), (1, b''))
expect('an odd address', ask(16, 4, 0x02380002, v), (1, b''))
expect('too few values', ask(16, 4, 0x02380000, v[:20]), (1, b''))
expect('the program goes on', ask(0, 1, 0, b'')[0], 0)
emu.stdin.close(); emu.wait()
print('call:', 'passed' if not problems else f'{problems} PROBLEMS')
sys.exit(problems != 0)
