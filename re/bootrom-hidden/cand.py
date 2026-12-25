# candidate instructions for the hidden KiB, worked out by hand from the probes. level: S sure, L likely, O open
C={}
def put(a,t,l='S'): C[0x100000+a]=(t,l)
for a,t in ((0x00,0x1025e4),(0x08,0x102620),(0x10,0x104864),(0x18,0x1020f8),(0x20,0x101f44),(0x28,0x10200c),(0x30,0x10220c),(0x38,0x102254),(0x40,0x100c44),(0x48,0x103d94),(0x50,0x104878)):
    put(a,f'l.j {t:#x}'); 
for a in range(0x04,0x50,8): put(a,'a zero word: l.j to itself (a run entered here stays here, however long)')
for a in range(0x1f8,0x300,4): put(a,'a zero word: l.j to itself (a run entered here stays here, however long)')
put(0x58,'a zero word: l.j to itself (a run entered here stays here, however long)'); put(0x5c,'a zero word: l.j to itself (a run entered here stays here, however long)')
put(0x60,'l.j 0x100174','L'); put(0x64,'a zero word: l.j to itself (a run entered here stays here, however long)'); put(0x68,'l.j 0x100198','L')
E='l.j 0x100164'
for a,t,l in (
 (0xec,'l.sw -4(r1),r9','S'),(0xf0,'l.sw -8(r1),r1','S'),(0xf4,'compare on r4 or branch: no effect seen','O'),(0xf8,'l.addi r1,r1,-8','S'),
 (0xfc,'compare on r4 or branch (case r4 = 0)','O'),(0x100,'compare on r4 (sets the flag)','O'),(0x104,'l.bf 0x100110','L'),(0x108,'l.jal 0x100bdc','S'),(0x10c,E,'L'),
 (0x110,'compare on r4 (sets the flag)','L'),(0x114,'l.bf 0x100120','L'),(0x118,'l.jal 0x100c00','S'),(0x11c,E,'L'),
 (0x120,'compare on r4 (sets the flag)','L'),(0x124,'l.bf 0x100130','L'),(0x128,'l.jal 0x1000a8','S'),(0x12c,E,'L'),
 (0x130,'compare on r4 (sets the flag)','L'),(0x134,'branch: target not settled','O'),(0x138,'compare on r4 (sets the flag)','L'),(0x13c,'l.bf 0x10014c','L'),(0x140,'l.jal 0x103b08','S'),(0x144,E,'L'),
 (0x148,'compare or branch: not settled','O'),(0x14c,'l.bf 0x100158','L'),(0x150,'l.jal 0x103ad8','L'),(0x154,E,'L'),
 (0x158,'compare on r4 (sets the flag)','L'),(0x15c,'l.bf 0x100164','L'),(0x160,'l.jal 0x100080','S'),
 (0x164,'l.addi r1,r1,8','S'),(0x168,'l.lwz r9,-4(r1)','S'),(0x16c,'l.lwz r1,-8(r1)','S'),(0x170,'l.jr r9','S'),
 (0x174,'l.sw -4(r1),r9','S'),(0x178,'l.sw -8(r1),r1','S'),(0x17c,'l.andi r4,r4,0x3','L'),(0x180,'l.addi r1,r1,-8','S'),(0x184,'l.jal 0x1000ec','S'),
 (0x188,'l.addi r1,r1,8','S'),(0x18c,'l.lwz r9,-4(r1)','S'),(0x190,'l.lwz r1,-8(r1)','S'),(0x194,'l.jr r9','S'),
 (0x198,'l.srli r4,r4,2','L'),(0x19c,'l.sw -4(r1),r9','S'),(0x1a0,'l.sw -8(r1),r1','S'),(0x1a4,'l.andi r4,r4,MASK (mask not known; gave 0 here)','O'),(0x1a8,'l.addi r1,r1,-8','S'),(0x1ac,'l.addi r4,r4,4','S'),(0x1b0,'l.jal 0x1000ec','S'),
 (0x1b4,'l.addi r1,r1,8','S'),(0x1b8,'l.lwz r9,-4(r1)','S'),(0x1bc,'l.lwz r1,-8(r1)','S'),(0x1c0,'l.jr r9','S'),
 (0x1c4,'l.sw -4(r1),r1','S'),(0x1c8,'no effect seen: perhaps a register write using r3','O'),(0x1cc,'no effect seen','O'),(0x1d0,'l.ori r4,r0,0x9000','L'),(0x1d4,'no effect seen','O'),(0x1d8,'l.addi r1,r1,-4','L'),
 (0x1dc,'no effect seen','O'),(0x1e0,'l.mfspr r3,r4,0 (reads register 0x9000: 0x01115084)','L'),(0x1e4,'l.ori r3,r3,0x20','L'),(0x1e8,'l.mtspr r4,r3,0 (writes it back with bit 5 set)','L'),
 (0x1ec,'l.addi r1,r1,4','S'),(0x1f0,'l.lwz r1,-4(r1)','S'),(0x1f4,'l.jr r9','S'),
 (0x300,'l.ori r3,r0,0x8850','S'),(0x304,'l.sw -4(r1),r9','S'),(0x308,'l.sw -28(r1),r14','S'),(0x30c,'l.sw -24(r1),r18','S'),(0x310,'l.sw -20(r1),r20','S'),(0x314,'l.sw -16(r1),r22','S'),
 (0x318,'l.sw -36(r1),r1','S'),(0x31c,'l.sw -32(r1),r2','S'),(0x320,'l.sw -12(r1),r24','S'),(0x324,'l.sw -8(r1),r26','S'),(0x328,'l.addi r4,r0,-4','S'),
 (0x32c,'l.mfspr r3,r3,0 (reads register 0x8850: 0x13000001 here)','S'),(0x330,'l.addi r1,r1,-36','S'),
 (0x334,'l.and r3,r3,r4 (r4 = -4: clears the two low bits)','S'),(0x338,'l.movhi r22,0','S'),
 (0x33c,'l.mtspr r0,r3,0x8850 (seen in the register itself; with bit 0 cleared it freezes a camera running as ours does)','S'),(0x340,'l.ori r3,r0,0x8848','S'),(0x344,'l.mfspr r3,r3,0 (reads register 0x8848: 0x01000003 here)','S'),
 (0x348,"l.ori r22,r22,0x4f74 (r22 = 0x4f74, the ROM's variables)",'S'),(0x350,'l.movhi r18,0x5','S')):
    put(a,t,l)
N='a zero word: l.j to itself (a run entered here stays here, however long)'
for a,t,l in (
 (0x6c,'l.jal 0x13ee58 if code (outside the ROM): probably data, not an instruction','O'),(0x78,N,'S'),(0x7c,N,'S'),
 (0x80,'l.sw -4(r1),r9','S'),(0x84,'l.sw -8(r1),r1','S'),(0x88,'l.lwz r3,4(r3)','S'),(0x8c,'l.addi r1,r1,-8','S'),(0x90,'l.jal 0x1001c4','S'),
 (0x94,'l.addi r1,r1,8','S'),(0x98,'l.lwz r9,-4(r1)','S'),(0x9c,'l.lwz r1,-8(r1)','S'),(0xa0,'l.jr r9','S'),
 (0xa4,'l.ori r4,r3,0 (copy r3 to r4)','L'),(0xa8,'l.lwz r4,4(r4)','S'),(0xac,'l.lwz r3,8(r3)','S'),(0xb0,'l.sw -4(r1),r9','S'),(0xb4,'l.sw -12(r1),r1','S'),(0xb8,'l.sw -8(r1),r2','S'),
 (0xbc,'compare r3 with r4 (set the flag here: l.sfne r3,r4?)','L'),(0xc0,'l.addi r1,r1,-12','S'),(0xc4,'branch on that flag, past the call (target not settled)','O'),
 (0xc8,'l.movhi r2,0x5e06','S'),(0xcc,'l.ori r2,r2,0x51f1','S'),(0xd0,'l.xor r3,r3,r2','S'),(0xd4,'l.jal 0x1001c4','S'),
 (0xd8,'l.addi r1,r1,12','S'),(0xdc,'l.lwz r9,-4(r1)','S'),(0xe0,'l.lwz r1,-12(r1)','S'),(0xe4,'l.lwz r2,-8(r1)','S'),(0xe8,'l.jr r9','S'),
 (0x128,'l.jal 0x1000a4','S'),
 (0x1c8,'no effect seen: probably writes r3 (the key) to a hardware register','O'),(0x1cc,'r3 = 0xeff40000 (l.movhi r3,0xeff4, or a register read)','L'),
 (0x1e0,'l.mfspr r3,r4,0 (reads register 0x9000, the flash SPI control: 0x01115084)','L'),
 (0x348,'froze the camera; sets r22 = 0x4f74 (l.ori r22,r22,0x4f74) seen from earlier entries','O'),(0x34c,'l.and r3,r3,r4','S'),(0x350,'froze the camera; l.movhi r18,0x5 seen from earlier entries','O'),(0x354,'l.mtspr r0,r3,0x8848 (any value but the one already there took the program down)','S'),
 (0x358,'l.movhi r20,0x10','S'),(0x35c,'l.jal 0x103c74','S'),(0x360,'l.jal 0x1039d0','S'),(0x364,'l.jal 0x100b84','S'),
 (0x368,'l.addi r14,r0,5','S'),(0x36c,'l.ori r18,r18,0x1d (r18 = 0x5001d)','L'),(0x370,'l.ori r20,r20,0x6230 (r20 = 0x106230, just under the table at 0x106234)','L'),(0x374,'no effect seen','O'),(0x378,'l.jal 0x100bbc','S'),
 (0x37c,'froze the camera: head of the table loop, calls the routine of the current entry','O'),
 (0x380,'l.movhi r1,0x0','S'),(0x384,'l.ori r1,r1,0x4f6c (the stack is reset)','S'),(0x388,'compare (sets the flag)','L'),(0x38c,'l.bf 0x10039c','L'),(0x390,'no effect seen','O'),(0x394,'l.jal 0x103c9c','S'),
 (0x398,'l.ori r26,r11,0 (keeps the call\'s result)','L'),(0x39c,'l.srli r14,r14,1','S'),(0x3a0,'r3 = 0 (l.addi r3,r0,0 or l.movhi)','L'),(0x3a4,'compare or branch: no effect seen','O'),(0x3a8,'jump or branch to 0x1003fc','L'),
 (0x3ac,'l.srli r14,r14,2','S'),(0x3b0,'l.j 0x100400','L'),(0x3b4,'no effect seen (a shift of r14 would not show)','O'),(0x3b8,'l.j 0x100400','L'),
 (0x3bc,'l.movhi r2,0x10','S'),(0x3c0,'l.ori r2,r2,0x6234 (first table entry)','S'),(0x3c4,'l.j 0x100400','L'),
 (0x3c8,'l.lwz r2,0(r20)','S'),(0x3cc,'l.movhi r3,0x10','S'),(0x3d0,'l.slli r2,r2,4','S'),(0x3d4,'l.ori r3,r3,0x6234','S'),(0x3d8,'l.addi r24,r0,0','L'),(0x3dc,'l.addi r2,r2,-16','S'),(0x3e0,'l.add r2,r2,r3 (entry number to table address)','S'),(0x3e4,'l.j 0x1003ac','L'),
 (0x3e8,'l.movhi r4,0x10','S'),(0x3ec,'l.ori r4,r4,0x6234','S'),(0x3f0,'compare r2 with r4: no effect seen','O'),(0x3f4,'branch: no effect seen','O'),(0x3f8,'l.addi r2,r2,-16 (previous table entry)','S'),(0x3fc,'no effect seen; runs on into 0x100400','O')):
    put(a,t,l)
# settled by the second pass and by probes entering with r4 = 0..8
E2='l.bf 0x100164'
for a,t,l in ((0xf4,'l.sfeqi r4,0','S'),(0xfc,E2+' (number 0: return)','S'),(0x100,'l.sfnei r4,1','S'),(0x104,'l.bf 0x100110','S'),(0x10c,'l.j 0x100164','S'),
 (0x110,'l.sfnei r4,2','S'),(0x114,'l.bf 0x100120','S'),(0x11c,'l.j 0x100164','S'),(0x120,'l.sfnei r4,3','S'),(0x124,'l.bf 0x100130','S'),(0x12c,'l.j 0x100164','S'),
 (0x130,'l.sfeqi r4,4','S'),(0x134,E2+' (number 4: return)','S'),(0x138,'l.sfnei r4,5','S'),(0x13c,'l.bf 0x100148','S'),(0x144,'l.j 0x100164','S'),
 (0x148,'l.sfnei r4,6','S'),(0x14c,'l.bf 0x100158','S'),(0x150,'l.jal 0x103ad8','S'),(0x154,'l.j 0x100164','S'),(0x158,'l.sfnei r4,7','S'),(0x15c,E2,'S'),
 (0x60,'l.j 0x100174','S'),(0x68,'l.j 0x100198','S'),(0x17c,'l.andi r4,r4,0x3','S'),(0x198,'l.srli r4,r4,2','S'),(0x1a4,'l.andi r4,r4,0x3','S'),
 (0xa4,'l.ori r4,r3,0 (copy r3 to r4)','S'),(0xbc,'compare r3 with r4 (l.sfne r3,r4 fits; only unequal values tried)','L'),(0xc4,'l.bf 0x1000d4 (skips the XOR with the constant)','S'),
 (0x6c,'l.jal 0x13ee58: a real call, to an address past the end of the 18 KiB ROM','L'),
 (0x3a8,'l.bnf 0x1003fc (flag set: goes on to 0x1003c8 by a path not settled)','O'),(0x3b0,'branch on the flag: set, to 0x1003e8; clear, on towards 0x100400','L'),(0x3b8,'branch on the flag: clear, to 0x100400; set, on to 0x1003bc','L'),
 (0x3f4,'branch on the flag: set, skips the step back of 0x1003f8','L'),(0x390,'branch on the flag: set, to 0x10039c; clear, on to the call','L'),(0x38c,'no effect seen','O'),(0x388,'compare (sets the flag)','L')):
    put(a,t,l)

put(0xbc,'l.sfne r3,r4 (each register changed alone flips the flag)')
put(0x348,'l.ori r22,r22,0x4f74 (r22 = 0x4f74, the variables of the ROM)')
put(0x350,'l.movhi r18,0x5')
put(0x6c,'l.jal 0x13ee58 (one step lands there with r9 = 0x100070). Past the end of the ROM, so it makes no sense as code. The word is 0x0400fb7b')
put(0x1c8,'l.mtspr r0,r3,0x9268 (the key; seen in the register)')
put(0x1cc,'l.movhi r3,0xeff4')
put(0x1d0,'l.ori r4,r0,0x9000')
put(0x1d4,'l.ori r3,r3,0x3caf (r3 = 0xeff43caf)')
put(0x1d8,'l.addi r1,r1,-4')
put(0x1dc,'l.mtspr r0,r3,0x9264 (seen in the register)')
put(0x1e0,'l.mfspr r3,r4,0 (reads register 0x9000, the flash SPI control)')
put(0x1e4,'l.ori r3,r3,0x20')
put(0x1e8,'l.mtspr r4,r3,0 (writes 0x9000 back with bit 5 set; with r4 changed the register is left alone, so the number comes from r4)')
put(0x368,'l.lwz r3,48(r22) (the key kept in the variables of the ROM)')
put(0x36c,'l.addi r14,r0,5 (the first code: sample the pins, start from the last entry)')
put(0x370,'l.ori r18,r18,0x1d (r18 = 0x5001d, the watchdog value)')
put(0x374,'l.ori r20,r20,0x6230 (r20 = 0x106230, the number of entries, just under the table)')
put(0x37c,'l.mtspr r0,r18,0x880c (feeds the watchdog; head of the loop). Deduced, not seen: the register reads the same whatever is written, but another value in r18 restarted the camera')
put(0x388,'l.andi r3,r14,1')
put(0x38c,'l.sfeqi r3,0')
put(0x390,'l.bf 0x10039c (bit 0 of the code clear: the pins are not sampled)')
put(0x398,'l.ori r26,r11,0 (keeps the sampled pins)')
put(0x39c,'l.srli r14,r14,1')
put(0x3a0,'l.andi r3,r14,3 (what to do: 0 stay, 1 first entry, 2 last entry, 3 previous entry)')
put(0x3a4,'l.sfeqi r3,2')
put(0x3a8,'l.bf 0x1003c8')
put(0x3ac,'l.sfeqi r3,3')
put(0x3b0,'l.bf 0x1003e8')
put(0x3b4,'l.sfeqi r3,1')
put(0x3b8,'l.bnf 0x1003fc')
put(0x3c4,'l.j 0x1003fc')
put(0x3d8,'l.addi r24,r0,0 (the count of tries)')
put(0x3e4,'l.j 0x1003fc')
put(0x3f0,'l.sfeq r2,r4 (already at the first entry?)')
put(0x3f4,'l.bf 0x1003fc')
put(0x3fc,'l.srli r14,r14,2 (what is left of the code goes to the count of tries, at 0x100400)')
put(0x054,'l.rfe: goes where SPR 0x40 points, as an l.rfe of ours does (three addresses). Without that, runs entered here did not come back')
put(0x070,'changes nothing and moves on to the next word: l.nop, or something with the same effect')
put(0x074,'l.rfe: goes where SPR 0x40 points, as an l.rfe of ours does (three addresses). Without that, runs entered here did not come back')
put(0x58,'changes nothing and moves on to the next word: l.nop, or something with the same effect')
put(0x78,'changes nothing and moves on to the next word: l.nop, or something with the same effect')
# these two were listed the other way round: entered at 0xac the four runs loaded r4 from 4(r4) and left r3 alone
put(0xa8,'l.lwz r3,8(r3)')
put(0xac,'l.lwz r4,4(r4)')

# when a cell was settled after the two passes: its count of tries stops there
SETTLED={0x100054:'2026-12-25 16:30',0x100074:'2026-12-25 16:30',0x100070:'2026-12-25 16:30',0x100058:'2026-12-25 14:59:25',0x100078:'2026-12-25 14:59:25',0x10006c:'2026-12-25 14:55:38',0x1001c8:'2026-12-25 14:55:38',0x1001cc:'2026-12-25 14:55:38',0x1001d0:'2026-12-25 14:55:38',0x1001d4:'2026-12-25 14:55:38',0x1001d8:'2026-12-25 14:55:38',0x1001dc:'2026-12-25 14:55:38',0x1001e0:'2026-12-25 14:55:38',0x1001e4:'2026-12-25 14:55:38',0x1001e8:'2026-12-25 14:55:38',0x100368:'2026-12-25 14:55:38',0x10036c:'2026-12-25 14:55:38',0x100370:'2026-12-25 14:55:38',0x100374:'2026-12-25 14:55:38',0x10037c:'2026-12-25 14:55:38',0x100388:'2026-12-25 14:55:38',0x10038c:'2026-12-25 14:55:38',0x100390:'2026-12-25 14:55:38',0x100398:'2026-12-25 14:55:38',0x10039c:'2026-12-25 14:55:38',0x1003a0:'2026-12-25 14:55:38',0x1003a4:'2026-12-25 14:55:38',0x1003a8:'2026-12-25 14:55:38',0x1003ac:'2026-12-25 14:55:38',0x1003b0:'2026-12-25 14:55:38',0x1003b4:'2026-12-25 14:55:38',0x1003b8:'2026-12-25 14:55:38',0x1003c4:'2026-12-25 14:55:38',0x1003d8:'2026-12-25 14:55:38',0x1003e4:'2026-12-25 14:55:38',0x1003f0:'2026-12-25 14:55:38',0x1003f4:'2026-12-25 14:55:38',0x1003fc:'2026-12-25 14:55:38',0x1000bc:'2026-12-25 14:05:00',0x1000bc:'2026-12-25 14:35:55',0x100300:'2026-12-25 14:35:55',0x10032c:'2026-12-25 14:35:55',0x100330:'2026-12-25 14:35:55',0x100334:'2026-12-25 14:35:55',0x100338:'2026-12-25 14:35:55',0x10033c:'2026-12-25 14:35:55',0x100340:'2026-12-25 14:35:55',0x100344:'2026-12-25 14:35:55',0x100348:'2026-12-25 14:35:55',0x10034c:'2026-12-25 14:35:55',0x100350:'2026-12-25 14:35:55',0x100354:'2026-12-25 14:35:55'}
# the words of these five are guesses from the readable ROM, where l.rfe is 0x24000000 and the word after it 0x15000000 (../bootrom-hidden.md)
for a,t in {84: '. Very likely word: 0x24000000', 116: '. Very likely word: 0x24000000', 88: '. Very likely word: 0x15000000', 120: '. Very likely word: 0x15000000', 112: '. Plausible word: 0x15000000'}.items(): C[0x100000+a]=(C[0x100000+a][0]+t,C[0x100000+a][1])
