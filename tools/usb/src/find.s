# Runs inside a program of ours (the debug link's request 16): counts the places from r3 to r4 where the three words are whose complements are in
# r5, r6 and r7. With an address in r8 it also makes the first two words `l.movhi r9` and `l.ori r9, r9` of that address.
# The complements: the words themselves would be found where the request is kept. src/receiver.rs has what the assembler makes of this:
#   or1k-appotech-elf-as -EL find.s -o find.o && or1k-appotech-elf-objdump -d find.o
.nodelay
.text
	l.addi r11,r0,0
	l.addi r15,r0,-1
1:	l.lwz r13,0(r3)
	l.xor r13,r13,r15
	l.sfne r13,r5
	l.bf 2f
	l.nop
	l.lwz r13,4(r3)
	l.xor r13,r13,r15
	l.sfne r13,r6
	l.bf 2f
	l.nop
	l.lwz r13,8(r3)
	l.xor r13,r13,r15
	l.sfne r13,r7
	l.bf 2f
	l.nop
	l.addi r11,r11,1
	l.sfeqi r8,0
	l.bf 2f
	l.nop
	l.srli r13,r8,16
	l.movhi r17,0x1920
	l.or r13,r13,r17
	l.sw 0(r3),r13
	l.andi r13,r8,0xffff
	l.movhi r17,0xa929
	l.or r13,r13,r17
	l.sw 4(r3),r13
2:	l.addi r3,r3,4
	l.sfltu r3,r4
	l.bf 1b
	l.nop
	l.jr r9
	l.nop
