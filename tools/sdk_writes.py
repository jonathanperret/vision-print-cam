"""The list of register writes the shared SDK code may make (sdk_writes.txt beside this file), for the images' check_writes.py and
check_disasm.py. A list that is missing, unreadable or malformed stops the check with a non-zero status: it never allows anything.
"""
import re
import sys
from pathlib import Path

LIST = Path(__file__).resolve().with_name('sdk_writes.txt')
# Pins no line may let the SDK move, by bank: PA3 (motor) PA6 (thermistor) PA9 (strobe); PB0 (lamp) PB5 (latch) PB6 (head supply);
# PD0 (motor) PD13 PD15 (head clock and data); PE10 PE11 (motor) PE15.
NEVER = {0: 0x0248, 1: 0x0061, 3: 0xa001, 4: 0x8c00}


def is_pin_register(reg):
    """0x8000..0x833c and 0x8380..0x83fc are per-bank pin registers (register + 4 * bank); 0x8340..0x837c are the pin selectors."""
    return 0x8000 <= reg <= 0x83ff and not 0x8340 <= reg <= 0x837f


def has_bit_rules(reg):
    """pin, pin selector, clock, power and analog registers: listed bit by bit"""
    return 0x8000 <= reg <= 0x83ff or 0x8800 <= reg <= 0x88ff


class Allowed:
    def __init__(self, path=LIST):
        self.registers, self.sites = {}, set()           # reg -> (rise, fall, file or None, function or None)
        try:
            text = Path(path).read_text()
        except (OSError, UnicodeError) as error:
            sys.exit(f'PROBLEMS: cannot read the list of allowed SDK writes: {error}')
        for number, line in enumerate(text.split('\n'), 1):
            words = line.split('#')[0].split()
            if not words:
                continue
            try:
                self._site(words) if words[0] == 'site' else self._register(words)
            except ValueError as error:
                sys.exit(f'PROBLEMS: {path}:{number}: {error}: {line.strip()}')
        if not self.registers or not self.sites:
            sys.exit(f'PROBLEMS: {path}: no register or no write site listed')

    def _register(self, words):
        only = (None, None)
        if words[-1].startswith('only='):
            file, _, function = words.pop()[5:].partition(':')
            only = (file, function or None)
        first, _, last = words[0].partition('..')
        first, last = int(first, 16), int(last or first, 16)
        if last < first or (last - first) % 4:
            raise ValueError('bad range')
        for reg in range(first, last + 4, 4):
            if words[1:] == ['any']:
                if has_bit_rules(reg):
                    raise ValueError(f'{reg:04x} is a pin or clock register: give rise= and fall=')
                rise = fall = None
            else:
                if len(words) != 3 or not words[1].startswith('rise=') or not words[2].startswith('fall=') or not has_bit_rules(reg):
                    raise ValueError('expected "rise=MASK fall=MASK" (pin and clock registers) or "any" (the others)')
                rise, fall = int(words[1][5:], 16), int(words[2][5:], 16)
                if is_pin_register(reg) and (rise | fall) & NEVER.get((reg >> 2) & 15, 0):
                    raise ValueError(f'{reg:04x}: lets the SDK move a print head, motor, lamp or PE15 pin')
            if reg in self.registers:
                raise ValueError(f'{reg:04x} listed twice')
            self.registers[reg] = (rise, fall) + only

    def _site(self, words):
        _, function, file, target, source, keep, ones, unknown = words
        source = source.removeprefix('from=')
        self.sites.add((function, file, None if target == 'computed' else int(target, 16),
                        None if source == '-' else source if source in ('same', 'other') else int(source, 16),
                        int(keep.removeprefix('keep='), 16), int(ones.removeprefix('ones='), 16), int(unknown.removeprefix('unknown='), 16)))

    def write(self, reg, file, functions, rose, fell):
        """the writes of one register by the SDK code of one source file, as the trace saw them -> (allowed, verdict)"""
        if reg not in self.registers:
            return False, 'NOT IN THE LIST'
        rise, fall, only_file, only_function = self.registers[reg]
        if only_file and file != only_file:
            return False, 'LISTED FOR %s ONLY' % only_file
        if only_function and {strip(f) for f in functions} != {only_function}:
            return False, 'LISTED FOR %s ONLY' % only_function
        if rise is None:
            return True, 'listed'
        if rose & ~rise:
            return False, 'BITS %08x ROSE, NOT IN THE LIST (may rise %08x)' % (rose & ~rise, rise)
        if fell & ~fall:
            return False, 'BITS %08x FELL, NOT IN THE LIST (may fall %08x)' % (fell & ~fall, fall)
        return True, 'listed (rise %08x, fall %08x)' % (rise, fall)

    def site(self, function, file, target, value):
        """one l.mtspr of the image; value as check_disasm.py's (source register, kept, ones, unknown)"""
        source = value[0] if value[0] is None or isinstance(value[0], (int, str)) else 'other'
        return (strip(function), file, target, source) + tuple(value[1:]) in self.sites


def strip(name):
    """the source function of one of GCC's clones"""
    return re.sub(r'\.(part|constprop|isra|lto_priv|cold)\.\d+', '', name)
