# The scripted session used for the equivalence checks: DOOM (it uses screen, sound and keys without a break): title, menu, new game, walk, turn, fire.
SESSION_PROGRAM="doom/image/build/doom.elf"
# On its card. The two builds make different cards (FAT32 by mkfat32.py, FAT16 by the page), so the RAM is not the same in both any more.
SESSION_CARD="APPS/doom1.wad=doom/image/build/doom1.wad"
SESSION_SECONDS=17
SESSION_KEYS="6.6:PRINT:0.2 7.6:SHUTTER:0.2 8.6:SHUTTER:0.2 9.6:SHUTTER:0.2 12.8:UP:1.0 14:M:0.4 14.6:SHUTTER:0.3 15.2:POWER:0.1"
SESSION_SHOTS="1 6.1 7.1 8.1 9.1 10.6 12.6 13.9 15 16.1"
