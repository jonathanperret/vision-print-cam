"""For check_writes.py and check_disasm.py beside this file: which register writes are apx's sensor.rs, capture.rs and printhead.rs, or its jpeg module's.

The compiler (rustc_codegen_gcc) writes no record of inlined calls, so addr2line gives the line of an inlined write as spr.rs, or as
nothing: by file name most of them would escape their rules, silently. The function's symbol is reliable instead: every public function of
the first two is #[inline(never)] and carries its module's name; those of printhead.rs have plain names, unmangled.
"""
import re
import sys

MODULE = re.compile(r'_3apx(?:6(sensor)|7(capture)|4(jpeg)|3(mic))[\dN]')      # Rust's v0 mangling: crate apx, module sensor or capture, then the function

PRINTHEAD = {'pst_job', 'pst_strobe_low', 'pst_cold_setup', 'strobe_pulse', 'head_shift_pass', 'head_latch', 'head_pins_setup', 'head_pins_restore', 'i2c_off',
             'i2c_route_restore', 'i2c_controller_restore', 'thermistor_pin_setup', 'thermistor_pin_restore', 'paper_pin_setup',
             'paper_pin_restore', 'motor_half_step', 'motor_all_off'}


def attribute(result):
    """pc -> (function, file) as addr2line gives it, with the file put right for apx's writes."""
    for pc, (function, file) in result.items():
        module = MODULE.search(function)
        if module:
            result[pc] = (function, next(filter(None, module.groups())) + '.rs')
        elif function.split('.')[0] in PRINTHEAD:
            result[pc] = (function, 'printhead.rs')
        elif file == 'spr.rs':
            sys.exit('%x %s: a register write by apx outside sensor.rs, capture.rs, jpeg, mic and printhead.rs: no rule covers it' % (pc, function))
    return result
