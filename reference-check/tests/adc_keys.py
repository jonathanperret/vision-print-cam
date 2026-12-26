# Test 3: one ADC reading of the key ladder (channel 3), following adc.md's "One reading" steps.
# Prints "N" if the reading is 1023 (no key, as adc.md says), "K" if not, and the raw value's high bit pattern is not printed.
import sys, os
sys.path.insert(0, os.path.dirname(__file__))
from orasm import *
prog = []; A = prog.extend
# UART set-up as in uart_hello.py (used to print the answer)
A([ori(4, 0, 0xC0), mtspr(0, 4, 0x8340)])
A([mfspr(5, 0, 0x8100), ori(6, 0, 0x80), or_(5, 5, 6), mtspr(0, 5, 0x8100)])
A([mfspr(5, 0, 0x8040), andi(5, 5, 0xff7f), mtspr(0, 5, 0x8040)])
A([ori(4, 0, 1249), mtspr(0, 4, 0x9084)]); A([ori(4, 0, 0x30), mtspr(0, 4, 0x908c)]); A([ori(4, 0, 0x10), mtspr(0, 4, 0x9080)])
def putc(ch, tag):
    A([ori(4, 0, ch), mtspr(0, 4, 0x9088)])
    A([('label', tag), mfspr(5, 0, 0x908c), andi(5, 5, 0x2), sfeqi(5, 0), ('bf', tag)])
    A([ori(4, 0, 1), mtspr(0, 4, 0x908c)])
# 1. clear bit 29 of 0x8840 (ADC clock gate, 0 = use it)
A(li32(6, 0xDFFFFFFF)); A([mfspr(5, 0, 0x8840), and_(5, 5, 6), mtspr(0, 5, 0x8840)])
# 2. channel 3 (10 + channel), divider 71
A([ori(4, 0, 0x13), mtspr(0, 4, 0x9170)])
A([ori(4, 0, 71), mtspr(0, 4, 0x9174)])
# 3. wait (about 14 us = ~2000 cycles at 144 MHz): 300 loops of ~7 instructions
A([ori(7, 0, 300)])
A([('label', 'w1'), addi(7, 7, -1), sfnei(7, 0), ('bf', 'w1'), nop()])
# 4. start: set bit 7 (0x93 = start | 10 | channel 3)
A([ori(4, 0, 0x93), mtspr(0, 4, 0x9170)])
A([ori(7, 0, 20)])
A([('label', 'w2'), addi(7, 7, -1), sfnei(7, 0), ('bf', 'w2'), nop()])
A([('label', 'busy'), mfspr(5, 0, 0x9170), andi(5, 5, 0x40), sfnei(5, 0), ('bf', 'busy'), nop()])
# 5. read result 9:0
A([mfspr(8, 0, 0x9178), andi(8, 8, 0x3ff)])
A([sfeqi(8, 1023), ('bf', 'nokey')]); A([nop()])
putc(ord('K'), 'pk'); A([('j', 'end'), nop()])
A([('label', 'nokey')]); putc(ord('N'), 'pn')
A([('label', 'end'), movhi(4, 0x0005), ori(4, 4, 0x0007), mtspr(0, 4, 0x880c), ('j', 'end'), nop()])
write_bin(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'adc_keys.bin'), assemble(prog))
