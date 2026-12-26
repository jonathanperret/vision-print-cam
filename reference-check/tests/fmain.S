# The program started from flash: what overview.md "What a program needs" lists, then a RAM test,
# UART, and the screen.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init                     # 1-4: interrupts, caches, watchdog, PA9
    l.jal   supplies                 # 5
    l.jal   uart_init                # the clock is the stage's 144 MHz
    l.jal   timer0_start
    l.lwz   r4, 0x3000(r0)
    li      r3, s1
    l.jal   show
    l.lwz   r4, 0x3004(r0)
    li      r3, s2
    l.jal   show
    l.lwz   r4, 0x3008(r0)
    li      r3, s3
    l.jal   show
    # RAM test: address as data over 64 KB at 1 MB steps
    li      r10, 0x02100000
    li      r12, 0x023f0000
    l.addi  r13, r0, 0
1:  l.sw    0(r10), r10
    l.sw    0(r12), r12
    l.lwz   r14, 0(r10)
    l.sfeq  r14, r10
    l.bf    2f
    l.addi  r13, r13, 1
2:  l.lwz   r14, 0(r12)
    l.sfeq  r14, r12
    l.bf    3f
    l.addi  r13, r13, 1
3:  l.addi  r10, r10, 4
    l.addi  r12, r12, 4
    li      r15, 0x02110000
    l.sfltu r10, r15
    l.bf    1b
    l.ori   r4, r13, 0
    li      r3, s4
    l.jal   show
    l.jal   dcache_on
    l.jal   screen_init
    l.jal   bars
    li      r3, 0x02100000
    li      r4, 115200
    l.jal   dflush
    li      r3, 0x02100000
    li      r4, 0x02112c00
    li      r5, 0x52081
    l.jal   screen_frame
    l.jal   backlight_on
    print   done
4:  l.j     4b

# power.md "Turning on", steps 1-10
supplies:
    push
    l.addi  r3, r0, 4                # PB6 low (PA9 was done in init)
    l.addi  r4, r0, 0x40
    l.addi  r5, r0, 0
    l.jal   pin_out
    bis     0x88e0, 0x40             # 2
    l.addi  r3, r0, 0x40             # 3
    l.addi  r4, r0, 0x06
    l.jal   pm_write
    l.addi  r3, r0, 0x42             # 4
    l.addi  r4, r0, 0xe0
    l.jal   pm_write
    l.addi  r3, r0, 0x44
    l.addi  r4, r0, 0
    l.jal   pm_write
    l.addi  r3, r0, 0x58             # 5
    l.jal   pm_read
    l.ori   r4, r11, 8
    l.addi  r3, r0, 0x58
    l.jal   pm_write
    l.addi  r3, r0, 0x40
    l.jal   pm_read
    l.ori   r4, r11, 0x10
    l.addi  r3, r0, 0x40
    l.jal   pm_write
    l.addi  r3, r0, 0x5a
    l.addi  r4, r0, 0x08
    l.jal   pm_write
    bic     0x8840, 0x20000          # 6
    wr      0x88e0, 0x240
    wr      0x88e4, 7
    l.addi  r3, r0, 0x42             # 7
    l.jal   pm_read
    l.ori   r4, r11, 0xe0
    l.addi  r3, r0, 0x42
    l.jal   pm_write
    l.addi  r3, r0, 0x54
    l.addi  r4, r0, 0x01
    l.jal   pm_write
    l.addi  r3, r0, 0x54
    l.jal   pm_read
    l.ori   r4, r11, 0x20
    l.addi  r3, r0, 0x54
    l.jal   pm_write
    bis     0x8868, 0x8000           # 8
    l.mfspr r31, r0, 0x8868
    li      r30, ~(3 << 13)
    l.and   r31, r31, r30
    l.ori   r31, r31, 2 << 13
    l.mtspr r0, r31, 0x8868
    l.jal   timer0_start
    l.addi  r3, r0, 40
    l.jal   delay_ms
    l.mfspr r31, r0, 0x8868          # 9
    li      r30, ~0x1f
    l.and   r31, r31, r30
    l.ori   r31, r31, 0x10
    l.mtspr r0, r31, 0x8868
    bis     0x8868, 0x20
    bis     0x886c, 0x1000           # 10
    bis     0x886c, 0x381f
    pop
    ret

    str     s1, "f860 "
    str     s2, "f844 "
    str     s3, "f848 "
    str     s4, "RAM test errors "
    str     done, "from flash: screen shown\n"
