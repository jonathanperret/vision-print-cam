# Stock firmware updater (static analysis, 2026-12-21). Everything below is from re/stock-211646.dis unless marked INFERRED.

## Answer in short
- 0x020175a8 is a boot-time "update from SD card" routine. It reads the file `DestBin.bin` (ASCII string at 0x02069c1c, mode 1 = read) from the root of the SD card and writes it raw to flash offset 0. Trigger: card present + file present at power-up. No key press.
- It does NO validation of the file (no size limit, no BLDR check, no CRC, no version). It first erases the WHOLE chip. After the write it reads back and compares byte by byte.
- It does not delete or rename the file and does not reboot (INFERRED from the absent calls, see 1.7): with the file left on the card it reflashes at every boot.

## 1. The routine
### 1.1 Where it is called
- App entry is 0x02000418: the vendor bootstrap (flash 0x200..; `l.movhi r2,0x200; l.ori r2,r2,0x418; l.jalr r2` at bootstrap 0x528, from dumps/stock-flash.bin) jumps there. 0x02000418 calls init 0x020000bc, then 0x02005a74 (40 PM status reads), then **0x020175a8 at 0x02000438**, then goes on with normal start (0x020062c0 etc.). There is a second thin wrapper at 0x02017984 (nobody calls it that I found; grep finds only 0x02000438 and 0x02017990).
- Sister firmwares have the same routine: Silvergear 0x02002728 (strings "upgrade failed!!!" at 0x02082eb8, the tag "upgrade" at 0x02082ecc, "DestBin.bin" in UTF-16 at 0x02082ed4, resource "resUpdateIconBuff"); Action Vision has "DestBin.bin" at 0x0205bd2c (used at 0x02002468). appotech-sdk/research and the DOOM repo do not document it (grep "DestBin|upgrade" finds nothing there). Our firmware has "upgrade" at 0x02069c28 (an allocation tag, not referenced by code) and no failure text.

### 1.2 Gate (0x020175f0..0x02017668)
1. `lbz 5(0x02083d24)` must be non-zero, else return -1 at once (0x020175f8..0x02017608). That byte is the SD state kept by the card poll 0x0200d3ec (0 none, 1/2 = card seen and mounted: stores at 0x0200d470/d4f0/d504). It is zeroed in init at 0x02000300 and the first poll runs at 0x02000348 (jal 0x0200d5ec, calls 0x0200d3e8 at 0x0200d644), i.e. BEFORE the updater. INFERRED: with a card inserted at power-up the flag is set in time; not verified by running (emulator not used).
2. Mount: 0x02060088(0) (zeroes a 564-byte volume object at 0x020940e0 and mounts, returns <0 on failure). On failure: SD re-init 0x02036ca0(0)+0x0203670c(0), mount again, then give up (-1).
3. Open: 0x020600e8("DestBin.bin", 1) -> file slot 0..3 (560-byte entries at 0x020831f8, size at +16). Fail -> return -1 (no message). Size: 0x020605c8(handle) = r20. Buffer: 0x02038960(4096,64) = 4 KiB work buffer r2 (NULL -> skip to cleanup).

### 1.3 What it shows
- Fills the screen (0x020243a8, colour 246), draws an icon/text (0x02024120 with 70,117,... = icon position), starts a 200 ms periodic callback 0x020174f0 (LED toggle through ioctl 0x20022e4 on the device id at struct+20, cmd 0x2000015) via 0x0201f13c(200, 0x020174f0), and a progress bar 0x02017568 (0..49 % while writing, 50..99 % while verifying; percentage = pos*100/size; update only on change). At the end waits 1 s (0x0201f0a0(1000)). Silvergear additionally prints "upgrade failed!!!" on error; ours has no such string.

### 1.4 Erase
- 0x02017768: `jal 0x020373fc`. That function is: write-enable (0x06) ; CS low, send **0xC7 (chip erase)** ('addi r3,r0,199' at 0x02037414 -> 0x0202a094 byte send), CS high ; busy wait 0x0203704c (cmd 05, up to 0x00f42400 polls). Returns 0 ok / -1 timeout. Silvergear twin 0x02039a34, Vision twin 0x02033140.
- If it returned <0 (timeout) it falls back to sector erase 0x0203732c for 0..size in 4 KiB steps (0x02017798..0x020177b0). If the chip erase "succeeded" nothing else is erased.
- So the **whole 2 MiB is erased every time**, including settings sector 0x1f8000 and the album index 0x1f9000 and all photos, whatever the size of the file. (INFERRED: if the chip had block-protect bits set, 0xC7 is ignored, the wait returns at once, programming then fails the verify with -3.)

### 1.5 Program (order matters)
- r22 = 512. `lseek(handle, 512)` (0x02060318). Loop (0x0201780c..0x02017828): read up to 4096 bytes (0x02060228(handle,buf,4096)); if 0 bytes -> done; `0x02037290(flash addr = r22, buf, n)` (256-byte page loop over 0x02037210, rounds length up to a page multiple); r22 += n; stop when r22 >= size.
- Then (0x02017830..0x02017878): `lseek(0)`, read 512 bytes, program them at flash 0. **So the 512-byte BLDR header (flash 0..0x1ff) is written LAST**; bootstrap 0x200..0x21ff and the app go first. A read error here returns -2.
- There is no other write: it does not touch 0x1f8000 etc. except through the file contents.

### 1.6 Verify
- 0x02017884..0x02017928: seek 0, then repeatedly read 2048 bytes of file and 2048 bytes of flash (0x02037148) and compare byte by byte (loop 0x02017910); mismatch or read error -> -3. Success -> 0. Result returned in r11 (caller at 0x02000438 ignores it).

### 1.7 After
- 0x0201792c: close (0x020601b0), free buffer (0x02038a30), 0x0200c7b4, 1 s delay, return. No unlink/rename/f_write on the card, no reset call, no key wait (none of the calls in the routine are such; 0x0200c7b4 and 0x02038a30 not opened in detail). So the old firmware, still in RAM, just continues booting; the new flash content takes effect at the next power cycle. INFERRED: file left on the card -> reflashed at every boot.

## 2. Use for installing a patched image
- Practical: put a full 2 MiB image named `DestBin.bin` (FAT root; name is passed as given, FAT is case-insensitive) on the card; stock firmware flashes it at the next power-up with the card in. Offsets are raw flash offsets (file byte 0 -> flash 0), so the file must be a full dump layout (header at 0, bootstrap at 0x200, app at 0x2200). dumps/stock-flash.bin is exactly that (2,097,152 bytes) and is the right base. Anything the file does not cover is blank 0xFF afterwards (settings, album, 0x1f8000 reads `ea070000 01000000 ...` in our dump): either take them from a fresh dump or accept the defaults.
- Checks that would reject our image: none in this routine (no header/CRC/size/version checks). Only the later BootROM/bootstrap checks apply: header `BLDR` at +4, 0x55aa, flag 5, load sector count at +0x28 (appotech-sdk/research/spi-boot-recovery.md lines 65..; spi-flash-map.md). appotech-sdk/tools/spi_image.py patches only the sector count and no CRC of the app is mentioned there (INFERRED: no app checksum; the table at 0x1fc000 is CRC-checked but that is for SDK overlays).
- Risk: (a) power loss between chip erase and the header write leaves flash blank or without header: the camera will not cold-boot. INFERRED: with no BLDR header the BootROM should fall into its USB loader, but this was not verified; the Silvergear recovery in spi-boot-recovery.md needed a hardware short to force the ROM loader when a bad image HAD a valid header. The header-last order makes the half-written case the "no header" case, which is the better one. Time of the whole thing: chip erase (seconds) + 2 MiB at 256 B pages + verify; runs from USB or battery. (b) Content wrong but header valid: same as a bad flash write; recover with our USB path (BootROM loader through 0xDA, then a flash restore) provided the stock image still brings up USB mass storage; if our image hangs before that, only the forced-ROM route remains. (c) Chip erase kills photos and settings. (d) Loop: with the file left on the card, the next boot reflashes again (harmless if identical, but a card left in with a broken image re-breaks it); remove/rename the file after the first flash (do it from the Mac before the next power-up; the camera will not).
- A small "boot hook" image must keep the whole stock image identical except the patch, else the verify is of the file, not of the camera behaviour (verify only compares file vs flash).
- Requires the owner's explicit go-ahead per AGENTS.md (flash write rule).

## 3. Accidental triggers to avoid
- Any file named `DestBin.bin` (any case) in the ROOT directory of the card's first FAT volume when the STOCK firmware boots with the card in. Not a subdirectory (name passed to open without path; INFERRED relative to root/current dir). Not a key combination.
- Even an empty or tiny `DestBin.bin` triggers the chip erase first (0 byte file: erase, then programs 512 bytes of the buffer at 0, which is the 4 KiB allocation's content, INFERRED zero-filled or not, either way no valid image): that bricks the camera until reflashed over the ROM loader. The test is size-agnostic.
- Our sd-launcher or any launcher image of ours is not affected (it does not run this code), but the stock firmware that boots from flash with our card will be. Do not name any output/backup file `DestBin.bin`; do not copy the camera's flash dump to the card under that name by accident.
- Not relevant to the trigger, but the same boot also needs the card flag at struct 0x02083d24+5 to be set; a card the stock firmware does not accept (64 GB exFAT, per AGENTS.md) simply skips the updater.

## Open points not verified
- Whether the 0x02083d24+5 flag is already non-zero when 0x020175a8 runs (static order says yes, not run).
- What 0x0200c7b4 and 0x02027f00 (called with 0/1) do at start/end of the update (UI/power-save related guess).
- BootROM behaviour on a blank or header-less flash.
