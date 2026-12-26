# The last instructions of the program in the camera's flash, sent with the new program (src/takeover.rs, which has what the assembler makes of
# this): they copy its pieces to their places, over the old one, clear what follows them, and enter it. The caches are left empty and off, as the
# BootROM's loader does; no stack, no address of their own.
#   or1k-appotech-elf-as -EL mover.s -o mover.o && or1k-appotech-elf-objdump -d mover.o
# r3: the stack for the new program. r4: where this is. After the last instruction: the entry, the number of pieces, and for each piece where it is,
# where it goes, its bytes, the bytes to clear after it; all multiples of 4.
.nodelay
.text
start:
	l.addi r5,r4,list-start
	l.lwz r4,0(r5)
	l.lwz r6,4(r5)
	l.addi r5,r5,8
	l.slli r6,r6,4
	l.add r6,r5,r6
	l.ori r7,r5,0
# the pieces
1:	l.sfeq r7,r6
	l.bf 4f
	l.nop
	l.lwz r8,0(r7)
	l.lwz r11,4(r7)
	l.lwz r12,8(r7)
	l.add r12,r11,r12
2:	l.sfeq r11,r12
	l.bf 3f
	l.nop
	l.lwz r13,0(r8)
	l.sw 0(r11),r13
	l.addi r8,r8,4
	l.addi r11,r11,4
	l.j 2b
	l.nop
3:	l.addi r7,r7,16
	l.j 1b
	l.nop
# what is cleared, when all has been copied
4:	l.sfeq r5,r6
	l.bf 7f
	l.nop
	l.lwz r11,4(r5)
	l.lwz r12,8(r5)
	l.add r11,r11,r12
	l.lwz r12,12(r5)
	l.add r12,r11,r12
5:	l.sfeq r11,r12
	l.bf 6f
	l.nop
	l.sw 0(r11),r0
	l.addi r11,r11,4
	l.j 5b
	l.nop
6:	l.addi r5,r5,16
	l.j 4b
	l.nop
# the data cache written back and dropped, both caches off
7:	l.movhi r11,0x0200
	l.movhi r13,0x0240
	l.addi r15,r0,255
8:	l.mtspr r0,r15,0x181c
	l.mtspr r0,r11,0x180c
	l.mtspr r0,r15,0x181c
	l.mtspr r0,r11,0x1814
	l.addi r11,r11,4096
	l.sfne r11,r13
	l.bf 8b
	l.nop
	l.mfspr r11,r0,0x1800
	l.andi r11,r11,0xfffe
	l.mtspr r0,r11,0x1800
	l.mfspr r11,r0,0x2000
	l.andi r11,r11,0xfffe
	l.mtspr r0,r11,0x2000
	l.ori r1,r3,0
# r7 0: not started from the flash (rust-sdk/jt5295/src/rt.rs)
	l.ori r7,r0,0
	l.ori r8,r0,0
	l.jr r4
	l.nop
list:
