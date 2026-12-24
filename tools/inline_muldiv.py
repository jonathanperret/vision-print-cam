#!/usr/bin/env python3
"""Puts the CPU's multiply and divide in the place of the calls to them, in a program as the linker left it. Host only.

    python3 tools/inline_muldiv.py LINKED.elf

For this CPU the compiler calls __mulsi3, __divsi3 and __udivsi3, which the SDK's hwmuldiv.S makes one instruction and a return. A call,
`l.jal __mulsi3`, has the size of that instruction, `l.mul r11,r3,r4`, and nothing after a call counts on the link register: the one can
stand where the other was. Saves about 8 cycles of 24 each time, and the cache a line. The file is changed in place, once: a second time
finds no calls."""
import sys

from elftools.elf.elffile import ELFFile

NAMES = ('__mulsi3', '__divsi3', '__udivsi3')
RETURN = 0x44004800  # l.jr r9


def main():
    path = sys.argv[1]
    with open(path, 'r+b') as f:
        elf = ELFFile(f)
        sections = [(s['sh_addr'], s['sh_offset'], bytearray(s.data())) for s in elf.iter_sections() if s['sh_flags'] & 4 and s['sh_type'] == 'SHT_PROGBITS']
        places = {s.name: s['st_value'] for s in elf.get_section_by_name('.symtab').iter_symbols() if s.name in NAMES}
        body, counts = {}, dict.fromkeys(NAMES, 0)
        for name, at in places.items():
            for address, _, code in sections:
                if address <= at < address + len(code):
                    first, second = (int.from_bytes(code[at - address + k:at - address + k + 4], 'little') for k in (0, 4))
                    # opcode 0x38, to r11 from r3 and r4, and back at once
                    if first & 0xfffff800 != 0xe1632000 or second != RETURN:
                        sys.exit(f'{path}: {name} is not one instruction and a return')
                    body[at] = (name, first)
        for address, offset, code in sections:
            for k in range(0, len(code) - 3, 4):
                word = int.from_bytes(code[k:k + 4], 'little')
                if word >> 26 == 1:
                    away = (word & 0x3ffffff) - ((word & 0x2000000) << 1)
                    if found := body.get(address + k + 4 * away):
                        code[k:k + 4] = found[1].to_bytes(4, 'little')
                        counts[found[0]] += 1
            f.seek(offset)
            f.write(code)
    print(f'{path}: ' + ', '.join(f'{n} calls of {name}' for name, n in counts.items()) + ' replaced by the instruction')


main()
