#!/usr/bin/env python3
"""The names of the JT5295's registers: checks their source, docs/hardware/registers.toml, and writes what is made from it.

    python3 tools/registers.py            check the source against the list (docs/hardware/soc/registers.md) and that every generated file is
                                          current; exit status 1 if anything is wrong
    python3 tools/registers.py write      write the generated files again
    python3 tools/registers.py names      print every register: number, name
    python3 tools/registers.py symbols    print every symbol of the assembler include file: name, value

It needs only Python (3.11 or later, for tomllib) and the files of this repository. The source's own header says how it is written.

Generated, each with a first line that says so:
    docs/hardware/soc/jt5295.inc         .equ lines for an assembler: registers, field masks, field positions, named values
    docs/hardware/soc/fields.md          the fields and values, as a page of the reference
    docs/hardware/soc/registers.md       its second column, Name, and nothing else of it
    emu/core/src/regnames.rs             the table the emulator names registers from

What is checked: every register of the list is in the source with the same number and the same letters of evidence, and the other way round;
no two symbols have the same name; every name can be a symbol of an assembler and an identifier in Rust or C; a field lies within 32 bits and
overlaps no other field of its register unless it says so; a named value fits its field.
"""
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / 'docs/hardware/registers.toml'
LIST = ROOT / 'docs/hardware/soc/registers.md'
INCLUDE = ROOT / 'docs/hardware/soc/jt5295.inc'
FIELDS = ROOT / 'docs/hardware/soc/fields.md'
RUST = ROOT / 'emu/core/src/regnames.rs'
NAME = re.compile(r'[A-Z][A-Z0-9_]*\Z')
ACCESS = {'r': 'read only', 'w': 'write only', 'rw': 'read and written'}


class Field:
    def __init__(self, register, d):
        self.short, self.description = d['name'], d.get('description', '')
        self.name = f'{register}_{self.short}'
        hi, _, lo = str(d['bits']).partition(':')
        self.hi, self.lo = int(hi), int(lo or hi)
        self.mask = ((1 << (self.hi - self.lo + 1)) - 1) << self.lo if 0 <= self.lo <= self.hi else 0
        self.values = d.get('values', {})
        self.overlaps = d.get('overlaps', False)

    @property
    def bits(self):
        return f'{self.hi}:{self.lo}' if self.hi != self.lo else str(self.lo)


class Register:
    def __init__(self, number, name, peripheral, d, fields, by_offset):
        self.number, self.name, self.peripheral, self.by_offset = number, name, peripheral, by_offset
        self.description, self.access, self.known = d.get('description', ''), d.get('access'), d.get('known', '')
        self.fields = [Field(name, f) for f in fields]
        self.values = d.get('values', {})


def load(path=SOURCE):
    """The source as a list of Register, in the order of their numbers, and the list of what is wrong with its form."""
    data, wrong, registers = tomllib.loads(path.read_text()), [], []
    spaces = {s['name'] for s in data.get('space', [])}
    types = {t['name']: t for t in data.get('type', [])}
    for p in data.get('peripheral', []):
        if p.get('space', 'spr') not in spaces:
            wrong.append(f'{p["name"]}: no address space {p.get("space")}')
        described = types[p['type']]['register'] if 'type' in p else p.get('register', [])
        short = {}
        for d in described:
            at = p['base'] + d['offset'] if 'offset' in d else d['number']
            for i in range(d.get('dim', 1)):
                number = at + 4 * i
                if 'name' not in d:
                    name = f'{p["name"]}_{number - p["base"]:0{p.get("offset_digits", 2)}X}'
                elif d['name'] == '':
                    name = p['name']
                else:
                    if ('dim' in d) != ('%s' in d['name']):
                        wrong.append(f'{p["name"]}_{d["name"]}: a name has %s if and only if the register has dim')
                    name = f'{p["name"]}_{d["name"].replace("%s", str(d.get("first", 0) + i))}'
                fields = d.get(f'fields_{i}', d.get('fields', []))
                if 'fields_as' in d:
                    if d['fields_as'] in short:
                        fields = short[d['fields_as']]
                    else:
                        wrong.append(f'{name}: fields_as names {d["fields_as"]}, which is not a register before it in {p["name"]}')
                short[d.get('name')] = fields
                registers.append(Register(number, name, p['name'], d | {'known': p['known']} if 'known' in p else d, fields, 'name' not in d))
    return sorted(registers, key=lambda r: r.number), wrong


def symbols(registers):
    """Every symbol of the include file: (name, value, comment)."""
    out = []
    for r in registers:
        out.append((r.name, r.number, r.description))
        for k, v in r.values.items():
            out.append((f'{r.name}_{k}', v, 'value'))
        for f in r.fields:
            out.append((f.name, f.mask, f'bit{"s" if f.hi != f.lo else ""} {f.bits}: {f.description}'))
            out.append((f.name + '_POS', f.lo, ''))
            for k, v in f.values.items():
                out.append((f'{f.name}_{k}', v << f.lo, f'{f.short} = {v:#x}' if v > 9 else f'{f.short} = {v}'))
    return out


def listed():
    """The list's rows: (numbers of the first cell, the letters of its last cell)."""
    rows = []
    for line in LIST.read_text().splitlines():
        cells = [c.strip() for c in line.split('|')]
        if len(cells) < 6 or not re.match(r'`[0-9a-f]{4}`', cells[1]):
            continue
        groups = []
        for a, b in re.findall(r'`([0-9a-f]{4})`(?:\s*[–-]\s*`([0-9a-f]{4})`)?', cells[1]):
            groups.append(list(range(int(a, 16), int(b, 16) + 1, 4)) if b else [int(a, 16)])
        rows.append((groups, cells[-2]))
    return rows


def check(registers, wrong):
    by_number = {}
    for r in registers:
        if r.number in by_number:
            wrong.append(f'{r.number:04x} is twice in the source: {by_number[r.number].name}, {r.name}')
        by_number[r.number] = r
        if r.access not in (None, *ACCESS):
            wrong.append(f'{r.name}: access {r.access!r} is none of r, w, rw')
        taken = 0
        for f in r.fields:
            if not 0 <= f.lo <= f.hi <= 31:
                wrong.append(f'{f.name}: bits {f.bits} are not within 31:0')
            elif taken & f.mask and not f.overlaps:
                wrong.append(f'{f.name}: bits {f.bits} overlap another field of {r.name} (say overlaps = true if that is meant)')
            if not f.overlaps:
                taken |= f.mask
            for k, v in f.values.items():
                if v << f.lo & ~f.mask:
                    wrong.append(f'{f.name}_{k}: {v:#x} does not fit bits {f.bits}')
        for k, v in r.values.items():
            if not 0 <= v <= 0xffffffff:
                wrong.append(f'{r.name}_{k}: {v:#x} is not a 32-bit value')
    seen = {}
    for name, value, _ in symbols(registers):
        if not NAME.match(name):
            wrong.append(f'{name}: not a name of capitals, digits and underscores that starts with a letter')
        if name in seen:
            wrong.append(f'{name} is the name of two things')
        seen[name] = value
    in_list = {}
    for groups, known in listed():
        for n in (n for g in groups for n in g):
            in_list[n] = known
    for n in sorted(set(in_list) - set(by_number)):
        wrong.append(f'{n:04x} is in the list and not in the source')
    for n in sorted(set(by_number) - set(in_list)):
        wrong.append(f'{n:04x} ({by_number[n].name}) is in the source and not in the list')
    for n in sorted(set(in_list) & set(by_number)):
        if by_number[n].known != in_list[n]:
            wrong.append(f'{n:04x} ({by_number[n].name}): known = "{by_number[n].known}" in the source, {in_list[n]} in the list')
    wrong += written(registers)
    return wrong


def written(registers):
    """A name written beside a number, in the pages (`NAME` (`0x9084`)) and in the emulator's texts (NAME (9084)), is that
    number's name; and every name the pages' assembler blocks use on a line that reads or writes a register is defined."""
    wrong = []
    by_number = {r.number: r.name for r in registers}
    defined = {name for name, _, _ in symbols(registers)}
    prefixes = {r.name.split('_')[0] for r in registers}
    pairs = [(ROOT / 'docs/hardware', '*.md', re.compile(r'`([A-Z][A-Z0-9_]*)` \(`0x([0-9a-f]{4})`\)')),
             (ROOT / 'emu', '*.rs', re.compile(r'\b([A-Z][A-Z0-9]*_[A-Z0-9_]*|GPIO[A-E]) \(([0-9a-f]{4})\)')),
             (ROOT / 'emu', '*.md', re.compile(r'\b([A-Z][A-Z0-9]*_[A-Z0-9_]*|GPIO[A-E]) \(([0-9a-f]{4})\)'))]
    for folder, pattern, pair in pairs:
        for path in sorted(folder.rglob(pattern)):
            if 'target' in path.parts or path in (FIELDS, RUST):
                continue
            text = path.read_text()
            for m in pair.finditer(text):
                n = int(m[2], 16)
                if by_number.get(n) != m[1]:
                    line = text.count('\n', 0, m.start()) + 1
                    wrong.append(f'{path.relative_to(ROOT)}:{line}: {m[1]} is written beside {m[2]}, '
                                 f'which is {by_number.get(n, "no register of the source")}')
            if pattern != '*.md' or folder.name != 'hardware':
                continue
            for m in re.finditer(r'`([A-Z][A-Z0-9]*)_([A-Z0-9_]+)`', text):
                if m[1] in prefixes and m[1] + '_' + m[2] not in defined:
                    line = text.count('\n', 0, m.start()) + 1
                    wrong.append(f'{path.relative_to(ROOT)}:{line}: {m[1]}_{m[2]} is not a name of the source')
            fenced = False
            for number, line in enumerate(text.split('\n'), 1):
                if line.startswith('```'):
                    fenced = not fenced
                elif fenced and re.match(r'\s*(\w+:\s*)?(l\.m[ft]spr|wr|setb|clrb|field|zero)\s', line):
                    for word in re.findall(r'\b[A-Z][A-Z0-9]*_[A-Z0-9_]+\b', line.split('#')[0]):
                        if word not in defined:
                            wrong.append(f'{path.relative_to(ROOT)}:{number}: {word} is not a name of the source')
    return wrong


# ---- what is generated

def include(registers):
    out = ['# Generated by tools/registers.py from docs/hardware/registers.toml: do not edit.',
           '# Names for the registers of the JT5295, for an assembler: .include "jt5295.inc". The names are this project\'s; the numbers are the key.',
           '#   NAME              the number of a special register, for l.mfspr and l.mtspr',
           '#   NAME_FIELD        a field\'s mask, in place: what to set, clear or test',
           '#   NAME_FIELD_POS    the number of the field\'s lowest bit',
           '#   NAME_FIELD_VALUE  a value of the field, in place: OR it in',
           '#   NAME_VALUE        a value of the whole register',
           '# A name of the form PERIPHERAL_xx, xx the hexadecimal offset in the peripheral, says nothing of what the register does.']
    peripheral = None
    for r in registers:
        if r.peripheral != peripheral:
            peripheral = r.peripheral
            out.append('')
        own = [(r.name, r.number, r.description)] + symbols([r])[1:]
        width = max(len(n) for n, _, _ in own)
        for i, (name, value, comment) in enumerate(own):
            number = f'0x{value:04x}' if i == 0 else f'0x{value:08x}' if not name.endswith('_POS') else str(value)
            out.append((f'.equ {name + ",":<{max(width + 1, 24)}} {number}'.ljust(52) + (f'# {comment}' if comment else '')).rstrip())
    return '\n'.join(out) + '\n'


def rust(registers):
    out = ['// Generated by tools/registers.py from docs/hardware/registers.toml: do not edit.',
           '//! The names of the chip\'s registers, as the hardware reference has them (docs/hardware/soc/registers.md).',
           '',
           '/// Every register that has a name, in the order of the numbers.',
           f'pub static NAMES: [(u16, &str); {len(registers)}] = [']
    out += [f'    (0x{r.number:04x}, "{r.name}"),' for r in registers]
    out += ['];', '',
            '/// The name of register `spr`, if it has one.',
            'pub fn name(spr: u32) -> Option<&\'static str> {',
            '    NAMES.binary_search_by(|&(n, _)| u32::from(n).cmp(&spr)).ok().map(|i| NAMES[i].1)',
            '}', '',
            '/// A register for a log line: `UART0_BAUD (9084)`, or the number alone when it has no name.',
            'pub struct Label(pub u32);', '',
            'impl core::fmt::Display for Label {',
            '    fn fmt(&self, f: &mut core::fmt::Formatter<\'_>) -> core::fmt::Result {',
            '        match name(self.0) {',
            '            Some(name) => write!(f, "{} ({:04x})", name, self.0),',
            '            None => write!(f, "{:04x}", self.0),',
            '        }', '    }', '}', '']
    return '\n'.join(out)


def code(value):
    """A hexadecimal number as the pages write it: with 0x when it is made of digits only and has more than one."""
    h = f'{value:x}'
    return f'`0x{h}`' if h.isdigit() and len(h) > 1 else f'`{h}`'


def fields_page(registers):
    out = ['# Names of the fields', '',
           '<!-- Generated by tools/registers.py from docs/hardware/registers.toml: do not edit. -->', '',
           'The names of the fields and of the values of the registers, for the registers that have any: what the assembler include file',
           '[jt5295.inc](jt5295.inc) defines beside the registers\' own names, which are in [registers.md](registers.md). How the names are made:',
           '[../README.md](../README.md#names). What a field does, and how it is known, is on the page of its peripheral; this page only names.', '',
           '- `REGISTER_FIELD` is the field\'s **mask**, in place: `UART0_CON_EN` is `0x10`, bit 4.',
           '- `REGISTER_FIELD_POS` is the number of its lowest bit: `UART0_CON_EN_POS` is 4.',
           '- `REGISTER_FIELD_VALUE` is a value of the field, in place, to OR in: `PMUX_CON0_UARTTX_PA7` is 6 << 5.',
           '- `REGISTER_VALUE` is a value of the whole register: `WDT_CON_STOP` is `0x5500`.', '']
    peripheral = None
    for r in registers:
        if not r.fields and not r.values:
            continue
        if r.peripheral != peripheral:
            peripheral = r.peripheral
        out += [f'## `{r.name}` (`0x{r.number:04x}`)', '', r.description + '.', '']
        if r.fields:
            out += ['| Field | Bits | Mask | Meaning | Values |', '|---|---|---|---|---|']
            for f in r.fields:
                values = ', '.join(f'`{f.name}_{k}` = {v}' for k, v in f.values.items())
                out.append(f'| `{f.name}` | {f.bits} | {code(f.mask)} | {f.description[0].upper() + f.description[1:]} | {values} |')
            out.append('')
        if r.values:
            out += ['| Value of the register | |', '|---|---|']
            out += [f'| `{r.name}_{k}` | {code(v)} |' for k, v in r.values.items()]
            out.append('')
    return '\n'.join(out)


def name_cells(registers):
    """For the list: the Name cell of each row, by the text of its first cell."""
    by_number = {r.number: r.name for r in registers}
    def cell(groups):
        parts = []
        for g in groups:
            names = [by_number.get(n, '?') for n in g]
            parts.append(f'`{names[0]}`' if len(names) == 1 else f'`{names[0]}`–`{names[-1]}`')
        return ', '.join(parts)
    return cell


def with_names(registers):
    """The list with its second column, Name, written again; every other cell as it is."""
    cell, out = name_cells(registers), []
    lines = LIST.read_text().split('\n')
    for i, line in enumerate(lines):
        parts = line.split('|')
        if len(parts) >= 6 and parts[1].strip() == 'Register':
            named = parts[2].strip() == 'Name'
            out.append(line if named else '|'.join([parts[0], parts[1], ' Name ', *parts[2:]]))
        elif len(parts) >= 6 and set(parts[1].strip()) == {'-'} and i and lines[i - 1].split('|')[1].strip() == 'Register':
            named = lines[i - 1].split('|')[2].strip() == 'Name'
            out.append(line if named else '|'.join([parts[0], parts[1], '---', *parts[2:]]))
        elif len(parts) >= 6 and re.match(r'`[0-9a-f]{4}`', parts[1].strip()):
            groups = []
            for a, b in re.findall(r'`([0-9a-f]{4})`(?:\s*[–-]\s*`([0-9a-f]{4})`)?', parts[1]):
                groups.append(list(range(int(a, 16), int(b, 16) + 1, 4)) if b else [int(a, 16)])
            named = bool(re.fullmatch(r' (`[A-Z][A-Z0-9_]*`|[–, ?]|`\?`)+ ', parts[2])) and len(parts) >= 7
            rest = parts[3:] if named else parts[2:]
            out.append('|'.join([parts[0], parts[1], f' {cell(groups)} ', *rest]))
        else:
            out.append(line)
    return '\n'.join(out)


def generated(registers):
    return {INCLUDE: include(registers), FIELDS: fields_page(registers), LIST: with_names(registers), RUST: rust(registers)}


def main(arguments):
    registers, wrong = load()
    what = arguments[0] if arguments else 'check'
    if what == 'names':
        print('\n'.join(f'{r.number:04x} {r.name}' for r in registers))
    elif what == 'symbols':
        print('\n'.join(f'{name} {value:#x}' for name, value, _ in symbols(registers)))
    elif what in ('check', 'write'):
        wrong = check(registers, wrong)
        if what == 'write' and not wrong:
            for path, text in generated(registers).items():
                if not path.exists() or path.read_text() != text:
                    path.write_text(text)
                    print('written:', path.relative_to(ROOT))
        elif not wrong:
            wrong += [f'{path.relative_to(ROOT)} is not what the source gives: run  python3 tools/registers.py write'
                      for path, text in generated(registers).items() if not path.exists() or path.read_text() != text]
        if wrong:
            sys.exit('\n'.join(wrong))
        offsets, fields = sum(r.by_offset for r in registers), sum(len(r.fields) for r in registers)
        values = sum(len(r.values) + sum(len(f.values) for f in r.fields) for r in registers)
        print(f'{len(registers)} registers: {len(registers) - offsets} named by role, {offsets} by offset; {fields} fields, {values} named values')
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main(sys.argv[1:])
