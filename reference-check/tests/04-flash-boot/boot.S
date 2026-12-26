# Item 4 of the reference check: a program in a flash image made here, started by the BootROM from the flash.
# It is loaded to on-chip RAM at 0x2000 (the header says so), needs no PSRAM, and prints on the UART.
# Written from soc/boot.md (header, state when a program starts), soc/programs.md, camera/power.md ("Turning on",
# steps 1 to 3 only), soc/clocks-power.md (PLL1 via the start-up's values), soc/uart.md.
    .nodelay
    .macro li reg, value
    l.movhi \reg, ((\value) >> 16) & 0xffff
    l.ori   \reg, \reg, (\value) & 0xffff
    .endm
    .macro wr number, value
    li      r3, \value
    l.mtspr r0, r3, \number
    .endm
    .macro setb number, mask
    l.mfspr r3, r0, \number
    li      r4, \mask
    l.or    r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro clrb number, mask
    l.mfspr r3, r0, \number
    li      r4, ~(\mask)
    l.and   r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro wait ms
    l.addi  r3, r0, \ms
    l.jal   delay
    .endm
    .macro pc ch
    l.addi  r3, r0, \ch
    l.jal   uart_put
    .endm
    .macro pmic number, value              # register = value (power.md, "The bus": write = number + 1)
    l.addi  r5, r0, \number
    l.addi  r6, r0, \value
    l.jal   pmic_write
    .endm

    .section .text
    .global _start
_start:                                     # entered by the BootROM: r0 not guaranteed, stack not set
    l.movhi r0, 0
    l.ori   r1, r0, 0x3f00                  # stack in on-chip RAM, below the BootROM's
    clrb    0x0018, 6                       # interrupts off
    wr      0x880c, 0x50005                 # the watchdog runs already: feed it
    # power.md "Turning on", steps 1 to 3: PA9 low and PB6 low first, then the bus, then keep the camera on
    clrb    0x8000, 0x200
    setb    0x8380, 0x200
    clrb    0x8100, 0x200
    clrb    0x8140, 0x200
    clrb    0x8040, 0x200
    clrb    0x81c0, 0x200
    clrb    0x8200, 0x200
    clrb    0x8004, 0x40
    setb    0x8384, 0x40
    clrb    0x8104, 0x40
    clrb    0x8144, 0x40
    clrb    0x8044, 0x40
    clrb    0x81c4, 0x40
    clrb    0x8204, 0x40
    setb    0x88e0, 0x40                    # 2: the bus on
    pmic    0x40, 0x06                      # 3: the camera stays on after POWER is let go
    wr      0x880c, 0x50005

    # the CPU's clock: 144 MHz, as the start-up of the examples (USB let go, timer 0 running, the switch)
    clrb    0xa004, 0x40
    wr      0x9800, 0x721
    wr      0x9808, 0x3fff
    li      r5, 0x112a8800
    l.addi  r6, r0, 0x1123
    l.jal   set_clock

    # UART on PA7 at 115200 (soc/programs.md)
    l.mfspr r3, r0, 0x8340
    l.addi  r4, r0, -1024
    l.and   r3, r3, r4
    l.ori   r3, r3, 0x00c0
    l.mtspr r0, r3, 0x8340
    setb    0x8100, 0x80
    clrb    0x8040, 0x80
    wr      0x9084, 1249                    # 144,000,000 / 115200 - 1
    setb    0x908c, 0x30
    setb    0x9080, 0x10

    pc      'F'
    pc      'L'
    pc      'A'
    pc      'S'
    pc      'H'
    pc      ' '
    pc      'B'
    pc      'O'
    pc      'O'
    pc      'T'
    pc      ' '
    pc      'O'
    pc      'K'
    pc      13
    pc      10
loop:
    wr      0x880c, 0x50005
    wait    500
    pc      '.'
    l.j     loop

# r3 = byte, to the UART (leaf). Clobbers r4.
uart_put:
    l.mtspr r0, r3, 0x9088
ut_sent:
    l.mfspr r4, r0, 0x908c
    l.andi  r4, r4, 2
    l.sfeqi r4, 0
    l.bf    ut_sent
    l.addi  r4, r0, 1
    l.mtspr r0, r4, 0x908c
    l.jr    r9

# r3 milliseconds at 144 MHz, feeding the watchdog every millisecond
delay:
    l.sfeqi r3, 0
    l.bf    delay_done
    li      r4, 0x50005
    l.mtspr r0, r4, 0x880c
    l.addi  r4, r0, 24000
delay_turn:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    delay_turn
    l.addi  r3, r3, -1
    l.j     delay
delay_done:
    l.jr    r9

# PMIC bus (power.md, "The bus"): r3 in and out; the select, byte and deselect routines are leaves
pmic_select:
    l.mfspr r4, r0, 0x88e0
    l.ori   r4, r4, 0x140
    l.mtspr r0, r4, 0x88e0
    l.jr    r9
pmic_deselect:
    l.mfspr r4, r0, 0x88e0
    l.addi  r5, r0, -257
    l.and   r4, r4, r5
    l.mtspr r0, r4, 0x88e0
    l.jr    r9
pmic_byte:
    l.mtspr r0, r3, 0x88ec
pmic_busy:
    l.mfspr r4, r0, 0x88e0
    l.andi  r4, r4, 8
    l.sfnei r4, 0
    l.bf    pmic_busy
    l.mfspr r3, r0, 0x88ec
    l.jr    r9
# r5 = register, r6 = value
pmic_write:
    l.or    r23, r9, r0
    l.jal   pmic_select
    l.addi  r3, r5, 1
    l.jal   pmic_byte
    l.or    r3, r6, r0
    l.jal   pmic_byte
    l.jal   pmic_deselect
    l.jr    r23

# the clock change (soc/clocks-power.md, "PLL1"), in one block of 32 bytes
    .balignl 32, 0x15000000
set_clock:
    l.mtspr r0, r5, 0x885c
    l.mtspr r0, r6, 0x8858
    l.addi  r4, r0, 500
sc_wait:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    sc_wait
    l.jr    r9
