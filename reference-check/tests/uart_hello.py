# Test 1: PA7 UART at 115200, from the uart.md "To set it up" steps, then send "HELLO\n" and spin.
# Built with orasm.py; to be run as: vpcemu --entry 2000000 --ram 2000000:uart_hello.bin
import sys, os
sys.path.insert(0, os.path.dirname(__file__))
from orasm import *

prog = []
A = prog.extend
# 1. 0x8340 bits 9:5 = 6 (UART output on PA7), bits 4:0 = 0 (no input)
A(li32(4, 0xC0)); A([mtspr(0, 4, 0x8340)])
# 2. set bit 7 of 0x8100 (peripheral pin)
A([mfspr(5, 0, 0x8100)]); A(li32(6, 0x80)); A([or_(5, 5, 6), mtspr(0, 5, 0x8100)])
# 3. clear bit 7 of 0x8040 (direction: output)
A([mfspr(5, 0, 0x8040)]); A([andi(5, 5, 0xff7f), mtspr(0, 5, 0x8040)])
# 4. divider 1249 for 115200 at 144 MHz
A([ori(4, 0, 1249), mtspr(0, 4, 0x9084)])
# 5. set bits 5:4 of 0x908c (acknowledge at set-up)
A([ori(4, 0, 0x30), mtspr(0, 4, 0x908c)])
# 6. set bit 4 of 0x9080 (UART on)
A([ori(4, 0, 0x10), mtspr(0, 4, 0x9080)])
# 7. send the bytes: write data, wait for bit 1 of status, acknowledge with 1
msg = b"HELLO\n"
for ch in msg:
    A([ori(4, 0, ch), mtspr(0, 4, 0x9088)])
    lbl = 'w_%d_%d' % (len(prog), ch)
    A([('label', lbl), mfspr(5, 0, 0x908c), andi(5, 5, 0x2), sfeqi(5, 0), ('bf', lbl)])
    A([ori(4, 0, 1), mtspr(0, 4, 0x908c)])
# 8. spin forever
# feed the watchdog with time 7 (29.1 s) per loop: 0x880c = 0005000n (n = 7)
A([('label', 'end'), movhi(4, 0x0005), ori(4, 4, 0x0007), mtspr(0, 4, 0x880c), ('j', 'end'), nop()])

write_bin(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'uart_hello.bin'), assemble(prog))
