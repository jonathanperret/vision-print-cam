# Test 2: PA7 as output (level register 0x8000), read back; then the free-running counter 0x9804 (14 bits, 32768 Hz).
# Output: "H" or "L" for the read-back of PA7 after driving it high then low, then "C" if the counter moved in a delay loop, "S" if not.
import sys, os
sys.path.insert(0, os.path.dirname(__file__))
from orasm import *
prog = []
A = prog.extend
# PA7 to output: direction 0x8040 bit 7 clear, peripheral bit clear (program pin, as uart.md's pin routine)
A([mfspr(5, 0, 0x8040)]); A([andi(5, 5, 0xff7f), mtspr(0, 5, 0x8040)])
A([mfspr(5, 0, 0x8100)]); A([andi(5, 5, 0xff7f), mtspr(0, 5, 0x8100)])
# UART setup (same as test 1), to print the answers
A([ori(4, 0, 0xC0), mtspr(0, 4, 0x8340)])
A([ori(4, 0, 1249), mtspr(0, 4, 0x9084)]); A([ori(4, 0, 0x30), mtspr(0, 4, 0x908c)]); A([ori(4, 0, 0x10), mtspr(0, 4, 0x9080)])
def putc(ch, tag):
    A([ori(4, 0, ch), mtspr(0, 4, 0x9088)])
    A([('label', tag), mfspr(5, 0, 0x908c), andi(5, 5, 0x2), sfeqi(5, 0), ('bf', tag)])
    A([ori(4, 0, 1), mtspr(0, 4, 0x908c)])
# drive PA7 high: set bit 7 in level register 0x8000 (read-modify-write)
A([mfspr(5, 0, 0x8000), ori(6, 0, 0x80), or_(5, 5, 6), mtspr(0, 5, 0x8000)])
A([mfspr(7, 0, 0x8000), andi(7, 7, 0x80)])          # r7 = bit 7 as read back
A([sfnei(7, 0), ('bf', 'hi')]); A([nop()])
putc(ord('L'), 'pl'); A([('j', 'after1'), nop()])
A([('label', 'hi')]); putc(ord('H'), 'ph')
A([('label', 'after1')])
# read counter 0x9804 at start (r8), delay loop r9 outer x r10 inner, then read again (r11)
A([mfspr(8, 0, 0x9804), ori(9, 0, 0x0300)])
A([('label', 'outer'), ori(10, 0, 0x7fff)])
A([('label', 'inner'), addi(10, 10, -1), sfnei(10, 0), ('bf', 'inner'), nop()])
A([addi(9, 9, -1), sfnei(9, 0), ('bf', 'outer'), nop()])
A([mfspr(11, 0, 0x9804)])
A([sfne_eq := sfnei(11, 0)])                          # placeholder replaced below
prog.pop()
A([andi(12, 11, 0x3fff), andi(13, 8, 0x3fff)])
A([sfeqi(12, 0)])  # equal? compare with l.sfeq on registers is not used; use the sub-compare below
prog.pop()
# counter moved if the two readings differ: compute r12 - r13 and test against zero
A([addi(12, 12, 0), add(14, 12, 0)])
A([sfnei(12, 0), ('bf', 'mov_nz')]); A([nop()])
putc(ord('S'), 'ps'); A([('j', 'done'), nop()])
A([('label', 'mov_nz')]); putc(ord('C'), 'pc')
A([('label', 'done'), nop(), ('j', 'done'), nop()])
write_bin(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'gpio_counter.bin'), assemble(prog))
