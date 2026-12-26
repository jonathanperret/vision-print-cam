# The print head and the motor (docs/hardware/camera/printer.md, "A job", "A line"): the
# thermistor, the job's set-up, one motor half-step and one line of 384 dots (a ramp), then
# step 9 (PA9 low, motor 0, PB6 low). A feed of the paper is not done: one line only.
    .nodelay
    .include "vpc.inc"
    .include "pm.inc"
    .include "pup-util.inc"
    .include "pup-head.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    PUTS    msg_start
    l.jal   pm_on                      # the supplies and the bus, first (power.md)
    l.nop

    l.jal   adc_read_ch1               # the thermistor: 404 or less is too hot; 51 to 999 is one
    l.nop
    l.or    r20, r3, r0
    PUTS    msg_adc
    PUTHEX  r20
    PUTS    msg_nl
    l.sfleui r20, 404
    l.bf    too_hot
    l.nop
    l.sfgtui r20, 999
    l.bf    no_thermistor
    l.nop

    # the motor's phases low, as outputs (the page's start-up list), then the job's steps 1 to 4
    PIN_OUT 3, 0, 0
    PIN_OUT 4, 10, 0
    PIN_OUT 0, 3, 0
    PIN_OUT 4, 11, 0
    HEAD_START
    l.mfspr r3, r0, 0x8000             # step 5: PA7, 1 = no paper
    l.andi  r3, r3, 0x80
    l.sfnei r3, 0
    l.bf    no_paper
    l.nop
    l.ori   r26, r0, 0                 # step 6: phases 0, 840 us
    l.ori   r20, r0, 0
    l.jal   motor_set
    l.nop
    WAIT_US 840
    l.jal   head_line                  # step 7: one line
    l.nop
    l.sfnei r3, 0
    l.bf    no_paper
    l.nop
    PUTS    msg_line
    l.j     stop
    l.nop

too_hot:
    PUTS    msg_hot
    l.j     stop
    l.nop
no_thermistor:
    PUTS    msg_nothermistor
    l.j     stop
    l.nop
no_paper:
    PUTS    msg_nopaper
stop:
    HEAD_STOP                          # step 9: PA9 low, motor 0, PB6 low
    SETSPR  0x880c, 0x5500             # my assumption: the feeds started the watchdog; stop it
    PUTS    msg_done
9:  l.j     9b
    l.nop

    .include "pup-head-routines.inc"

    .section .bytes, "a"
msg_start:        .asciz "print head: one line\n"
msg_adc:          .asciz "thermistor (ADC 1): "
msg_nl:           .asciz "\n"
msg_hot:          .asciz "too hot: no print\n"
msg_nothermistor: .asciz "no thermistor: no print\n"
msg_nopaper:      .asciz "no paper: no print\n"
msg_line:         .asciz "line done\n"
msg_done:         .asciz "job stopped as the page says (step 9)\n"
