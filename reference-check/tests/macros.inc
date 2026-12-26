# Macros. Registers: the library uses r3-r9, r11, r19-r31; a test keeps state in r2, r10, r12-r18.
    .nodelay
.macro li rd, v
    l.movhi \rd, hi(\v)
    l.ori   \rd, \rd, lo(\v)
.endm
.macro rd rd, spr               # read a special register
    l.mfspr \rd, r0, \spr
.endm
.macro wrr rs, spr              # write a register value
    l.mtspr r0, \rs, \spr
.endm
.macro wr spr, v                # write a constant
    li      r31, \v
    l.mtspr r0, r31, \spr
.endm
.macro bis spr, mask            # set bits
    l.mfspr r31, r0, \spr
    li      r30, \mask
    l.or    r31, r31, r30
    l.mtspr r0, r31, \spr
.endm
.macro bic spr, mask            # clear bits
    l.mfspr r31, r0, \spr
    li      r30, ~(\mask)
    l.and   r31, r31, r30
    l.mtspr r0, r31, \spr
.endm
.macro push
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
.endm
.macro pop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
.endm
.macro call f
    l.jal   \f
.endm
.macro ret
    l.jr    r9
.endm
.macro print label              # send a zero-terminated string on the UART
    li      r3, \label
    l.jal   puts
.endm
.macro str label, text
    .pushsection .bytes, "a"
\label: .asciz "\text"
    .popsection
.endm
