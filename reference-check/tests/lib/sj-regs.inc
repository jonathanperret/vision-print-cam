# Helpers shared by the sensors-jpeg tests.
# sj_put_words: r3 = first special register, r4 = address of words, r5 = how many.
sj_put_words:
    l.lwz   r6, 0(r4)
    l.mtspr r3, r6, 0
    l.addi  r3, r3, 4
    l.addi  r4, r4, 4
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    sj_put_words
    l.nop
    l.jr    r9
    l.nop
