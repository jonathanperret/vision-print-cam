# Builds keys.bin: a little-endian OpenRISC program for the camera, loaded at 0x02000000.
# Encodes the instructions directly (no assembler is installed). No delay slots.
import struct, sys
BASE = 0x02000000
items = []  # ('w', fn(pc, labels)->word) | ('label', name) | ('bytes', data) | ('la', reg, label) 

def W(f): items.append(('w', f))
def I(word): W(lambda pc, L, w=word: w)
def BR(kind, label): W(lambda pc, L, k=kind, l=label: k | ((L[l] - pc) // 4 & 0x3ffffff))
def LA(reg, label):
    items.append(('la', reg, label))
def label(n): items.append(('label', n))

def movhi(d, k): return (0x06 << 26) | (d << 21) | (k & 0xffff)
def ori(d, a, k): return (0x2a << 26) | (d << 21) | (a << 16) | (k & 0xffff)
def andi(d, a, k): return (0x29 << 26) | (d << 21) | (a << 16) | (k & 0xffff)
def addi(d, a, k): return (0x27 << 26) | (d << 21) | (a << 16) | (k & 0xffff)
def lbz(d, a, k): return (0x23 << 26) | (d << 21) | (a << 16) | (k & 0xffff)
def and_(d, a, b): return (0x38 << 26) | (d << 21) | (a << 16) | (b << 11) | 0x3
def sub(d, a, b): return (0x38 << 26) | (d << 21) | (a << 16) | (b << 11) | 0x2
def sfeqi(a, k): return (0x2f << 26) | (0x0 << 21) | (a << 16) | (k & 0xffff)
def sfnei(a, k): return (0x2f << 26) | (0x1 << 21) | (a << 16) | (k & 0xffff)
def sfgeui(a, k): return (0x2f << 26) | (0x3 << 21) | (a << 16) | (k & 0xffff)
def sfltui(a, k): return (0x2f << 26) | (0x4 << 21) | (a << 16) | (k & 0xffff)
def sfne(a, b): return (0x39 << 26) | (0x1 << 21) | (a << 16) | (b << 11)
def jr(b): return (0x11 << 26) | (b << 11)
def mfspr(d, a, k): return (0x2d << 26) | (d << 21) | (a << 16) | (k & 0xffff)
def mtspr(a, b, k): return (0x30 << 26) | (((k >> 11) & 0x1f) << 21) | (a << 16) | (b << 11) | (k & 0x7ff)
BF, BNF, J, JAL = 0x04 << 26, 0x03 << 26, 0x00 << 26, 0x01 << 26

# ---- program: UART on PA7 at 115200, ADC channel 3 (the keys), timer 0 for pacing ----
I(ori(3, 0, 0xc0)); I(mtspr(0, 3, 0x8340))                          # pin of UART output = PA7
I(mfspr(4, 0, 0x8100)); I(ori(4, 4, 0x80)); I(mtspr(0, 4, 0x8100))  # pin mux: UART on PA7
I(mfspr(4, 0, 0x8040)); I(movhi(5, 0xffff)); I(ori(5, 5, 0xff7f)); I(and_(4, 4, 5)); I(mtspr(0, 4, 0x8040))
I(ori(3, 0, 0x4e1)); I(mtspr(0, 3, 0x9084))                          # 115200 baud
I(mfspr(4, 0, 0x908c)); I(ori(4, 4, 0x30)); I(mtspr(0, 4, 0x908c))
I(mfspr(4, 0, 0x9080)); I(ori(4, 4, 0x10)); I(mtspr(0, 4, 0x9080))  # UART on
I(mfspr(4, 0, 0x8840)); I(movhi(5, 0xdfff)); I(ori(5, 5, 0xffff)); I(and_(4, 4, 5)); I(mtspr(0, 4, 0x8840))  # ADC clock on
I(ori(3, 0, 71)); I(mtspr(0, 3, 0x9174))                             # ADC 1 MHz
LA(11, 'banner'); BR(JAL, 'print')
label('main')
I(movhi(3, 5)); I(ori(3, 3, 5)); I(mtspr(0, 3, 0x880c))          # feed the watchdog (50005)
I(ori(3, 0, 0x13)); I(mtspr(0, 3, 0x9170))                           # channel 3, on, no start
I(ori(3, 0, 0x93)); I(mtspr(0, 3, 0x9170))                           # start
I(ori(6, 0, 2000)); label('dl'); I(addi(6, 6, -1)); I(sfnei(6, 0)); BR(BF, 'dl')
label('aw'); I(mfspr(4, 0, 0x9170)); I(andi(4, 4, 0x40)); I(sfnei(4, 0)); BR(BF, 'aw')
I(mfspr(7, 0, 0x9178)); I(andi(7, 7, 0x3ff))                         # r7 = ladder reading
I(sfgeui(7, 960)); BR(BF, 'k_none')
I(sfgeui(7, 856)); BR(BF, 'k_down')
I(sfgeui(7, 750)); BR(BF, 'k_print')
I(sfgeui(7, 608)); BR(BF, 'k_m')
I(sfgeui(7, 384)); BR(BF, 'k_back')
I(sfgeui(7, 190)); BR(BF, 'k_shutter')
I(sfgeui(7, 70)); BR(BF, 'k_up')
BR(J, 'k_power')
for name, sid, s in [('none', 0, 's_none'), ('down', 1, 's_down'), ('print', 2, 's_print'), ('m', 3, 's_m'),
                     ('back', 4, 's_back'), ('shutter', 5, 's_shutter'), ('up', 6, 's_up'), ('power', 7, 's_power')]:
    label('k_' + name); I(ori(8, 0, sid)); LA(11, s); BR(J, 'cmp')
label('cmp'); I(sfne(8, 12)); BR(BF, 'changed'); BR(J, 'ticks')
label('changed'); I(ori(12, 8, 0)); BR(JAL, 'print'); BR(J, 'ticks')
# wait about 1 ms on timer 0 (32768 Hz counter, 33 ticks)
label('ticks'); I(mfspr(4, 0, 0x9804)); I(andi(4, 4, 0x3fff))
label('tw'); I(mfspr(5, 0, 0x9804)); I(andi(5, 5, 0x3fff)); I(sub(5, 5, 4)); I(andi(5, 5, 0x3fff))
I(sfltui(5, 33)); BR(BF, 'tw'); BR(J, 'main')
# print the zero-terminated string at r11 over the UART, returns through r9
label('print'); label('pl'); I(lbz(13, 11, 0)); I(sfeqi(13, 0)); BR(BF, 'pe')
I(mtspr(0, 13, 0x9088))                                              # data
label('pb'); I(mfspr(14, 0, 0x908c)); I(andi(14, 14, 2)); I(sfeqi(14, 0)); BR(BF, 'pb')  # wait: byte gone
I(ori(15, 0, 1)); I(mtspr(0, 15, 0x908c)); I(addi(11, 11, 1)); BR(J, 'pl')
label('pe'); I(jr(9))
# strings
items.append(('label', 'banner')); items.append(('bytes', b'camera keys over UART (ADC 3, timer 0)\n\0'))
for n, s in [('s_none', b'-\n\0'), ('s_down', b'DOWN\n\0'), ('s_print', b'PRINT\n\0'), ('s_m', b'M\n\0'),
             ('s_back', b'BACK\n\0'), ('s_shutter', b'SHUTTER\n\0'), ('s_up', b'UP\n\0'), ('s_power', b'POWER\n\0')]:
    items.append(('label', n)); items.append(('bytes', s))

# pass 1: sizes and labels
L, pc = {}, 0
for it in items:
    if it[0] == 'label': L[it[1]] = pc
    elif it[0] == 'w': pc += 4
    elif it[0] == 'la': pc += 8
    elif it[0] == 'bytes': pc += (len(it[1]) + 3) // 4 * 4
# pass 2: encode
out, pc = b'', 0
for it in items:
    if it[0] == 'label': continue
    if it[0] == 'w':
        out += struct.pack('<I', it[1](BASE + pc, {k: BASE + v for k, v in L.items()}) & 0xffffffff); pc += 4
    elif it[0] == 'la':
        a = BASE + L[it[2]]
        out += struct.pack('<I', movhi(it[1], a >> 16)) + struct.pack('<I', ori(it[1], it[1], a & 0xffff)); pc += 8
    elif it[0] == 'bytes':
        d = it[1] + b'\0' * ((4 - len(it[1]) % 4) % 4); out += d; pc += len(d)
open(sys.argv[1] if len(sys.argv) > 1 else 'keys.bin', 'wb').write(out)
print('bytes', len(out), 'labels', {k: hex(BASE + v) for k, v in L.items() if k in ('main', 'print', 'ticks', 'banner')})
