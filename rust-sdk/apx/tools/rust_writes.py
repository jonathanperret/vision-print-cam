"""For the checks of the built images (photo-print's check_writes.py and check_disasm.py, run by the programs' tools/p5check.py): which
register writes are apx's sensor.rs and capture.rs, the Rust ports of the C files those checks have rules for.

The compiler (rustc_codegen_gcc) writes no record of inlined calls, so addr2line gives the line of an inlined write as spr.rs, or as
nothing: by file name most of them would escape their rules, silently. The function's symbol is reliable instead: every public function of
the two modules is #[inline(never)], and carries its module's name.
"""
import re
import sys

MODULE = re.compile(r'_3apx(?:6(sensor)|7(capture))\d')      # Rust's v0 mangling: crate apx, module sensor or capture, then the function


def install(cw):
    """To be called before check_disasm is imported: it takes these names from check_writes."""
    cw.SENSOR_FILE, cw.CAPTURE_FILE = 'sensor.rs', 'capture.rs'
    by_line = cw.where

    def where(elf, pcs):
        result = by_line(elf, pcs)
        for pc, (function, file) in result.items():
            module = MODULE.search(function)
            if module:
                result[pc] = (function, (module[1] or module[2]) + '.rs')
            elif file == 'spr.rs':
                sys.exit('%x %s: a register write by apx outside sensor.rs and capture.rs: no rule covers it' % (pc, function))
        return result
    cw.where = where
