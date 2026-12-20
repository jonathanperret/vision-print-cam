/* Callback entry, same convention as appotech-sdk/boot/flasher.S: the BootROM loader calls this with the request
 * block's address in r3 and expects a return through r9. Register save area at r3-0x100, stack top at r3-0x110. */
    .nodelay
    .section .text.entry,"ax",@progbits
    .global _start
_start:
    l.addi r11,r3,-0x100
    l.sw 0(r11),r1
    l.sw 4(r11),r2
    l.sw 8(r11),r9
    l.sw 12(r11),r10
    l.addi r1,r3,-0x110
    l.jal probe
    l.nop
    l.addi r11,r1,0x10
    l.lwz r1,0(r11)
    l.lwz r2,4(r11)
    l.lwz r9,8(r11)
    l.lwz r10,12(r11)
    l.jr r9
    l.nop
