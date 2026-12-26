# Makes a 2 MiB flash image: sector 0 is the header of docs/hardware/soc/boot.md ("The header", the least
# header for this camera's flash), the program starts at sector 1. Erased flash reads ff.
import struct, sys
code = open('code.bin', 'rb').read()
nsec = (len(code) + 511) // 512
hdr = bytearray(512)
hdr[0x000:0x002] = b'\x00\x00'            # 0: the header is not itself the program
hdr[0x002:0x004] = b'\x02\x00'
hdr[0x004:0x008] = b'BLDR'
hdr[0x009] = 0x01                          # fields at 0x020
hdr[0x00a] = 0x04                          # bit 2: no sum over the sector
struct.pack_into('<I', hdr, 0x020, 0x2000) # load to on-chip RAM 0x2000
struct.pack_into('<I', hdr, 0x024, 1)      # first sector: 1, counted from the header's
struct.pack_into('<I', hdr, 0x028, nsec)   # number of sectors
struct.pack_into('<I', hdr, 0x02c, 0x2000) # entry
hdr[0x038] = 0x00                          # NOR
hdr[0x039] = 0x08                          # read by DMA, one line
hdr[0x03c:0x040] = bytes([0x0f, 0xc0, 0x13, 0x03])
struct.pack_into('<I', hdr, 0x040, 5)      # clock divider of the flash, as the cameras as sold
hdr[0x1fe:0x200] = b'\x55\xaa'
img = bytearray(b'\xff' * (2 * 1024 * 1024))
img[0:512] = hdr
img[512:512 + nsec * 512] = code.ljust(nsec * 512, b'\x00')
open(sys.argv[1], 'wb').write(img)
print('sectors of program:', nsec, 'code bytes:', len(code))
