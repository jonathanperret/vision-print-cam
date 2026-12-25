//! The hidden first KiB of the BootROM (re/bootrom-hidden.md), as instructions for the CPU to fetch. Loads read zeros there, as on the
//! camera. MADE BY tools/hidden_rom.py from re/bootrom-hidden/listing.txt: change that, not this. Not a dump: each word is encoded
//! from what it was seen to do on the camera. BITS INFERRED: the effect was seen, the exact bits are guessed from the readable ROM.

#[rustfmt::skip]
pub static WORDS: [u32; 256] = [
    0x00000979, // 100000 l.j 0x1025e4
    0x00000000, // 100004 zero: l.j to itself
    0x00000986, // 100008 l.j 0x102620
    0x00000000, // 10000c zero: l.j to itself
    0x00001215, // 100010 l.j 0x104864
    0x00000000, // 100014 zero: l.j to itself
    0x00000838, // 100018 l.j 0x1020f8
    0x00000000, // 10001c zero: l.j to itself
    0x000007c9, // 100020 l.j 0x101f44
    0x00000000, // 100024 zero: l.j to itself
    0x000007f9, // 100028 l.j 0x10200c
    0x00000000, // 10002c zero: l.j to itself
    0x00000877, // 100030 l.j 0x10220c
    0x00000000, // 100034 zero: l.j to itself
    0x00000887, // 100038 l.j 0x102254
    0x00000000, // 10003c zero: l.j to itself
    0x00000301, // 100040 l.j 0x100c44
    0x00000000, // 100044 zero: l.j to itself
    0x00000f53, // 100048 l.j 0x103d94
    0x00000000, // 10004c zero: l.j to itself
    0x0000120a, // 100050 l.j 0x104878
    0x24000000, // 100054 BITS INFERRED: l.rfe: goes where SPR 0x40 points, as an l.rfe of ours does (three addresses). Without that, runs entered here did not come back. Very likely word: 0x24000000
    0x15000000, // 100058 BITS INFERRED: changes nothing and moves on to the next word: l.nop, or something with the same effect. Very likely word: 0x15000000
    0x00000000, // 10005c zero: l.j to itself
    0x00000045, // 100060 l.j 0x100174
    0x00000000, // 100064 zero: l.j to itself
    0x0000004c, // 100068 l.j 0x100198
    0x0400fb7b, // 10006c l.jal 0x13ee58 (one step lands there with r9 = 0x100070). Past the end of the ROM, so it makes no sense as code. The word is 0x0400fb7b
    0x15000000, // 100070 BITS INFERRED: changes nothing and moves on to the next word: l.nop, or something with the same effect. Plausible word: 0x15000000
    0x24000000, // 100074 BITS INFERRED: l.rfe: goes where SPR 0x40 points, as an l.rfe of ours does (three addresses). Without that, runs entered here did not come back. Very likely word: 0x24000000
    0x15000000, // 100078 BITS INFERRED: changes nothing and moves on to the next word: l.nop, or something with the same effect. Very likely word: 0x15000000
    0x00000000, // 10007c zero: l.j to itself
    0xd7e14ffc, // 100080 l.sw -4(r1),r9
    0xd7e10ff8, // 100084 l.sw -8(r1),r1
    0x84630004, // 100088 l.lwz r3,4(r3)
    0x9c21fff8, // 10008c l.addi r1,r1,-8
    0x0400004d, // 100090 l.jal 0x1001c4
    0x9c210008, // 100094 l.addi r1,r1,8
    0x8521fffc, // 100098 l.lwz r9,-4(r1)
    0x8421fff8, // 10009c l.lwz r1,-8(r1)
    0x44004800, // 1000a0 l.jr r9
    0xa8830000, // 1000a4 l.ori r4,r3,0 (copy r3 to r4)
    0x84630008, // 1000a8 l.lwz r3,8(r3)
    0x84840004, // 1000ac l.lwz r4,4(r4)
    0xd7e14ffc, // 1000b0 l.sw -4(r1),r9
    0xd7e10ff4, // 1000b4 l.sw -12(r1),r1
    0xd7e117f8, // 1000b8 l.sw -8(r1),r2
    0xe4232000, // 1000bc l.sfne r3,r4 (each register changed alone flips the flag)
    0x9c21fff4, // 1000c0 l.addi r1,r1,-12
    0x10000004, // 1000c4 l.bf 0x1000d4 (skips the XOR with the constant)
    0x18405e06, // 1000c8 l.movhi r2,0x5e06
    0xa84251f1, // 1000cc l.ori r2,r2,0x51f1
    0xe0631005, // 1000d0 l.xor r3,r3,r2
    0x0400003c, // 1000d4 l.jal 0x1001c4
    0x9c21000c, // 1000d8 l.addi r1,r1,12
    0x8521fffc, // 1000dc l.lwz r9,-4(r1)
    0x8421fff4, // 1000e0 l.lwz r1,-12(r1)
    0x8441fff8, // 1000e4 l.lwz r2,-8(r1)
    0x44004800, // 1000e8 l.jr r9
    0xd7e14ffc, // 1000ec l.sw -4(r1),r9
    0xd7e10ff8, // 1000f0 l.sw -8(r1),r1
    0xbc040000, // 1000f4 l.sfeqi r4,0
    0x9c21fff8, // 1000f8 l.addi r1,r1,-8
    0x1000001a, // 1000fc l.bf 0x100164 (number 0: return)
    0xbc240001, // 100100 l.sfnei r4,1
    0x10000003, // 100104 l.bf 0x100110
    0x040002b5, // 100108 l.jal 0x100bdc
    0x00000016, // 10010c l.j 0x100164
    0xbc240002, // 100110 l.sfnei r4,2
    0x10000003, // 100114 l.bf 0x100120
    0x040002ba, // 100118 l.jal 0x100c00
    0x00000012, // 10011c l.j 0x100164
    0xbc240003, // 100120 l.sfnei r4,3
    0x10000003, // 100124 l.bf 0x100130
    0x07ffffdf, // 100128 l.jal 0x1000a4
    0x0000000e, // 10012c l.j 0x100164
    0xbc040004, // 100130 l.sfeqi r4,4
    0x1000000c, // 100134 l.bf 0x100164 (number 4: return)
    0xbc240005, // 100138 l.sfnei r4,5
    0x10000003, // 10013c l.bf 0x100148
    0x04000e72, // 100140 l.jal 0x103b08
    0x00000008, // 100144 l.j 0x100164
    0xbc240006, // 100148 l.sfnei r4,6
    0x10000003, // 10014c l.bf 0x100158
    0x04000e62, // 100150 l.jal 0x103ad8
    0x00000004, // 100154 l.j 0x100164
    0xbc240007, // 100158 l.sfnei r4,7
    0x10000002, // 10015c l.bf 0x100164
    0x07ffffc8, // 100160 l.jal 0x100080
    0x9c210008, // 100164 l.addi r1,r1,8
    0x8521fffc, // 100168 l.lwz r9,-4(r1)
    0x8421fff8, // 10016c l.lwz r1,-8(r1)
    0x44004800, // 100170 l.jr r9
    0xd7e14ffc, // 100174 l.sw -4(r1),r9
    0xd7e10ff8, // 100178 l.sw -8(r1),r1
    0xa4840003, // 10017c l.andi r4,r4,0x3
    0x9c21fff8, // 100180 l.addi r1,r1,-8
    0x07ffffda, // 100184 l.jal 0x1000ec
    0x9c210008, // 100188 l.addi r1,r1,8
    0x8521fffc, // 10018c l.lwz r9,-4(r1)
    0x8421fff8, // 100190 l.lwz r1,-8(r1)
    0x44004800, // 100194 l.jr r9
    0xb8840042, // 100198 l.srli r4,r4,2
    0xd7e14ffc, // 10019c l.sw -4(r1),r9
    0xd7e10ff8, // 1001a0 l.sw -8(r1),r1
    0xa4840003, // 1001a4 l.andi r4,r4,0x3
    0x9c21fff8, // 1001a8 l.addi r1,r1,-8
    0x9c840004, // 1001ac l.addi r4,r4,4
    0x07ffffcf, // 1001b0 l.jal 0x1000ec
    0x9c210008, // 1001b4 l.addi r1,r1,8
    0x8521fffc, // 1001b8 l.lwz r9,-4(r1)
    0x8421fff8, // 1001bc l.lwz r1,-8(r1)
    0x44004800, // 1001c0 l.jr r9
    0xd7e10ffc, // 1001c4 l.sw -4(r1),r1
    0xc2401a68, // 1001c8 l.mtspr r0,r3,0x9268 (the key; seen in the register)
    0x1860eff4, // 1001cc l.movhi r3,0xeff4
    0xa8809000, // 1001d0 l.ori r4,r0,0x9000
    0xa8633caf, // 1001d4 l.ori r3,r3,0x3caf (r3 = 0xeff43caf)
    0x9c21fffc, // 1001d8 l.addi r1,r1,-4
    0xc2401a64, // 1001dc l.mtspr r0,r3,0x9264 (seen in the register)
    0xb4640000, // 1001e0 l.mfspr r3,r4,0 (reads register 0x9000, the flash SPI control)
    0xa8630020, // 1001e4 l.ori r3,r3,0x20
    0xc0041800, // 1001e8 l.mtspr r4,r3,0 (writes 0x9000 back with bit 5 set; with r4 changed the register is left alone, so the number comes from r4)
    0x9c210004, // 1001ec l.addi r1,r1,4
    0x8421fffc, // 1001f0 l.lwz r1,-4(r1)
    0x44004800, // 1001f4 l.jr r9
    0x00000000, // 1001f8 zero: l.j to itself
    0x00000000, // 1001fc zero: l.j to itself
    0x00000000, // 100200 zero: l.j to itself
    0x00000000, // 100204 zero: l.j to itself
    0x00000000, // 100208 zero: l.j to itself
    0x00000000, // 10020c zero: l.j to itself
    0x00000000, // 100210 zero: l.j to itself
    0x00000000, // 100214 zero: l.j to itself
    0x00000000, // 100218 zero: l.j to itself
    0x00000000, // 10021c zero: l.j to itself
    0x00000000, // 100220 zero: l.j to itself
    0x00000000, // 100224 zero: l.j to itself
    0x00000000, // 100228 zero: l.j to itself
    0x00000000, // 10022c zero: l.j to itself
    0x00000000, // 100230 zero: l.j to itself
    0x00000000, // 100234 zero: l.j to itself
    0x00000000, // 100238 zero: l.j to itself
    0x00000000, // 10023c zero: l.j to itself
    0x00000000, // 100240 zero: l.j to itself
    0x00000000, // 100244 zero: l.j to itself
    0x00000000, // 100248 zero: l.j to itself
    0x00000000, // 10024c zero: l.j to itself
    0x00000000, // 100250 zero: l.j to itself
    0x00000000, // 100254 zero: l.j to itself
    0x00000000, // 100258 zero: l.j to itself
    0x00000000, // 10025c zero: l.j to itself
    0x00000000, // 100260 zero: l.j to itself
    0x00000000, // 100264 zero: l.j to itself
    0x00000000, // 100268 zero: l.j to itself
    0x00000000, // 10026c zero: l.j to itself
    0x00000000, // 100270 zero: l.j to itself
    0x00000000, // 100274 zero: l.j to itself
    0x00000000, // 100278 zero: l.j to itself
    0x00000000, // 10027c zero: l.j to itself
    0x00000000, // 100280 zero: l.j to itself
    0x00000000, // 100284 zero: l.j to itself
    0x00000000, // 100288 zero: l.j to itself
    0x00000000, // 10028c zero: l.j to itself
    0x00000000, // 100290 zero: l.j to itself
    0x00000000, // 100294 zero: l.j to itself
    0x00000000, // 100298 zero: l.j to itself
    0x00000000, // 10029c zero: l.j to itself
    0x00000000, // 1002a0 zero: l.j to itself
    0x00000000, // 1002a4 zero: l.j to itself
    0x00000000, // 1002a8 zero: l.j to itself
    0x00000000, // 1002ac zero: l.j to itself
    0x00000000, // 1002b0 zero: l.j to itself
    0x00000000, // 1002b4 zero: l.j to itself
    0x00000000, // 1002b8 zero: l.j to itself
    0x00000000, // 1002bc zero: l.j to itself
    0x00000000, // 1002c0 zero: l.j to itself
    0x00000000, // 1002c4 zero: l.j to itself
    0x00000000, // 1002c8 zero: l.j to itself
    0x00000000, // 1002cc zero: l.j to itself
    0x00000000, // 1002d0 zero: l.j to itself
    0x00000000, // 1002d4 zero: l.j to itself
    0x00000000, // 1002d8 zero: l.j to itself
    0x00000000, // 1002dc zero: l.j to itself
    0x00000000, // 1002e0 zero: l.j to itself
    0x00000000, // 1002e4 zero: l.j to itself
    0x00000000, // 1002e8 zero: l.j to itself
    0x00000000, // 1002ec zero: l.j to itself
    0x00000000, // 1002f0 zero: l.j to itself
    0x00000000, // 1002f4 zero: l.j to itself
    0x00000000, // 1002f8 zero: l.j to itself
    0x00000000, // 1002fc zero: l.j to itself
    0xa8608850, // 100300 l.ori r3,r0,0x8850
    0xd7e14ffc, // 100304 l.sw -4(r1),r9
    0xd7e177e4, // 100308 l.sw -28(r1),r14
    0xd7e197e8, // 10030c l.sw -24(r1),r18
    0xd7e1a7ec, // 100310 l.sw -20(r1),r20
    0xd7e1b7f0, // 100314 l.sw -16(r1),r22
    0xd7e10fdc, // 100318 l.sw -36(r1),r1
    0xd7e117e0, // 10031c l.sw -32(r1),r2
    0xd7e1c7f4, // 100320 l.sw -12(r1),r24
    0xd7e1d7f8, // 100324 l.sw -8(r1),r26
    0x9c80fffc, // 100328 l.addi r4,r0,-4
    0xb4630000, // 10032c l.mfspr r3,r3,0 (reads register 0x8850: 0x13000001 here)
    0x9c21ffdc, // 100330 l.addi r1,r1,-36
    0xe0632003, // 100334 l.and r3,r3,r4 (r4 = -4: clears the two low bits)
    0x1ac00000, // 100338 l.movhi r22,0
    0xc2201850, // 10033c l.mtspr r0,r3,0x8850 (seen in the register itself; with bit 0 cleared it freezes a camera running as ours does)
    0xa8608848, // 100340 l.ori r3,r0,0x8848
    0xb4630000, // 100344 l.mfspr r3,r3,0 (reads register 0x8848: 0x01000003 here)
    0xaad64f74, // 100348 l.ori r22,r22,0x4f74 (r22 = 0x4f74, the variables of the ROM)
    0xe0632003, // 10034c l.and r3,r3,r4
    0x1a400005, // 100350 l.movhi r18,0x5
    0xc2201848, // 100354 l.mtspr r0,r3,0x8848 (any value but the one already there took the program down)
    0x1a800010, // 100358 l.movhi r20,0x10
    0x04000e46, // 10035c l.jal 0x103c74
    0x04000d9c, // 100360 l.jal 0x1039d0
    0x04000208, // 100364 l.jal 0x100b84
    0x84760030, // 100368 l.lwz r3,48(r22) (the key kept in the variables of the ROM)
    0x9dc00005, // 10036c l.addi r14,r0,5 (the first code: sample the pins, start from the last entry)
    0xaa52001d, // 100370 l.ori r18,r18,0x1d (r18 = 0x5001d, the watchdog value)
    0xaa946230, // 100374 l.ori r20,r20,0x6230 (r20 = 0x106230, the number of entries, just under the table)
    0x04000211, // 100378 l.jal 0x100bbc
    0xc220900c, // 10037c l.mtspr r0,r18,0x880c (feeds the watchdog; head of the loop). Deduced, not seen: the register reads the same whatever is written, but another value in r18 restarted the camera
    0x18200000, // 100380 l.movhi r1,0x0
    0xa8214f6c, // 100384 l.ori r1,r1,0x4f6c (the stack is reset)
    0xa46e0001, // 100388 l.andi r3,r14,1
    0xbc030000, // 10038c l.sfeqi r3,0
    0x10000003, // 100390 l.bf 0x10039c (bit 0 of the code clear: the pins are not sampled)
    0x04000e42, // 100394 l.jal 0x103c9c
    0xab4b0000, // 100398 l.ori r26,r11,0 (keeps the sampled pins)
    0xb9ce0041, // 10039c l.srli r14,r14,1
    0xa46e0003, // 1003a0 l.andi r3,r14,3 (what to do: 0 stay, 1 first entry, 2 last entry, 3 previous entry)
    0xbc030002, // 1003a4 l.sfeqi r3,2
    0x10000008, // 1003a8 l.bf 0x1003c8
    0xbc030003, // 1003ac l.sfeqi r3,3
    0x1000000e, // 1003b0 l.bf 0x1003e8
    0xbc030001, // 1003b4 l.sfeqi r3,1
    0x0c000011, // 1003b8 l.bnf 0x1003fc
    0x18400010, // 1003bc l.movhi r2,0x10
    0xa8426234, // 1003c0 l.ori r2,r2,0x6234 (first table entry)
    0x0000000e, // 1003c4 l.j 0x1003fc
    0x84540000, // 1003c8 l.lwz r2,0(r20)
    0x18600010, // 1003cc l.movhi r3,0x10
    0xb8420004, // 1003d0 l.slli r2,r2,4
    0xa8636234, // 1003d4 l.ori r3,r3,0x6234
    0x9f000000, // 1003d8 l.addi r24,r0,0 (the count of tries)
    0x9c42fff0, // 1003dc l.addi r2,r2,-16
    0xe0421800, // 1003e0 l.add r2,r2,r3 (entry number to table address)
    0x00000006, // 1003e4 l.j 0x1003fc
    0x18800010, // 1003e8 l.movhi r4,0x10
    0xa8846234, // 1003ec l.ori r4,r4,0x6234
    0xe4022000, // 1003f0 l.sfeq r2,r4 (already at the first entry?)
    0x10000002, // 1003f4 l.bf 0x1003fc
    0x9c42fff0, // 1003f8 l.addi r2,r2,-16 (previous table entry)
    0xb9ce0042, // 1003fc l.srli r14,r14,2 (what is left of the code goes to the count of tries, at 0x100400)
];
