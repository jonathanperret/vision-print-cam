# Ways into the camera over USB (and from the card): static search

2026-12-23, cloud session. Read in this camera's stock firmware (`dumps/stock-flash.bin`, RAM addresses as in `re/stock-211646.dis`). **Nothing here
was tried on the camera.** What `emu/fuzz` checked in the emulator, by calling the firmware's handlers without a USB controller, is said below. The tests, dropped without being run: `../docs/history/camera-tests.md`, U1 and U2.

## The USB identity

`0x02040778(mode)` picks the descriptors: 0 = `0219:3280` drive, 1 = `1908:3282` webcam and microphone, 2 = `1908:3283` webcam and drive.
The PC-connection task (`0x0200d7f8`) passes 0 if the card state (`0x02083d29`) is 4 and 1 otherwise. The other caller
(`0x0200cab0`) passes 3, which changes nothing. So **no path to mode 2 was found**; it looks unused on this model.

The PC-connection task picks the mode once, from the card state as it is then, and waits for nothing. The card gets to state 4 by a poll of its own
(`0x0200d3e8`, from `0x0200d424`, at most once per 10 ticks): it is mounted only after 50 polls in a row that see it (counter `0x020796c4`); a mount that
succeeds gives state 1, and the next poll state 4; one that fails is tried once more, and then gives state 2 until the card goes away. So a camera
plugged in before its card is ready would come up as webcam only; that a slow card loses this race is **inferred**. The owner sees it regularly and fixes
it by unplugging, turning the camera on, and plugging it in again.

**The stock firmware does not mount exFAT** (emulator, SDHC card of 256 MB, one partition): with a FAT32 volume the state is 4, with an exFAT one 2,
whichever of the partition types `0b` and `07` the table gives for either. Its flash has the text `FAT32` and nowhere `EXFAT`. A card above 32 GB with FAT32 has not been tried.

## Drive commands (dispatcher `0x02041804`)

| Command | Effect |
|---|---|
| `0xDA` | shuts the hardware down (`0x02041674`) and leaves the application for the BootROM loader. The known way in |
| `0xCD` | **calls the address in CDB bytes 1..4** (little endian; stored by `0x02041ba8`, called at `0x02041308`), with r3 = the parsed command block `0x02085478` (further values from CDB 5..15 at +56, +60, +64), r4 = `0x0208543c` |
| `0xCB`, CDB[5] = `f0` | calls `0x02036054` with CDB[4..7] big endian; not studied |
| `0xCB`, CDB[5] = `f1` / `f2` | writes / reads an image sensor register |

## Webcam mode still listens for them

- The service routine `0x0203f860` runs the drive dispatcher and then the video stream; it has one caller (`0x0200d8e8`), with no test of the
  mode around it.
- The bus-reset callback (`0x0203f388`) sets up endpoint 1 in both directions (`0x0204084c`) without looking at the mode.
- The webcam's configuration descriptor (`0x0206b510`) does not declare endpoint 1.

In the emulator, with USB started in webcam mode, a `0xDA` command block placed in endpoint 1's packet RAM reaches the loader hand-over
`0x02041674`, and a `0xCD` one jumps to the address it gives (`vpc-usbfuzz cbw`). Whether the real controller accepts the packet is what U1 tests.

So by the code, `0xDA` sent to bulk endpoint 1 OUT, as an ordinary mass-storage command block, should reach the loader **with no card**. A normal
operating system will not send to an endpoint missing from the descriptor; a USB host under our control can (a microcontroller with a
host port, or a patched Linux kernel).

### Sending it from macOS

User programs only get the pipes of the configuration descriptor. A kernel extension can correct that descriptor with the public
`IOUSBHostDevice::cacheDescriptor()`. One was written, compiled and link-checked on runners, **never loaded**, and removed on 2026-12-23
(`tools/macos-cardless/`, in Git up to commit `370d0e1`). It needs Reduced Security and SIP's kext signing check off. The property `kUSBConfigurationDescriptorOverride` of Apple's headers, which would have
needed no code, is not read by the USB driver of macOS 12.6 nor present in the kernels of macOS 15 and 26. A Linux machine needs a small kernel module instead, a
microcontroller host nothing.

## Requests any computer can send in webcam mode: a crash, no way in

Vendor requests are refused (`0x02040598` takes only standard and class ones). Class requests: replies are cut to the requested length
(`0x02040230`), and data from the host is copied in fixed sizes (3, 7 or 22 bytes) into matching buffers. Extension unit 4 only returns constant tables.

**A class request with wIndex `0x0200` or `0x0500` calls a handler that is never installed** (`0x02040514`, pointer at `0x020854e0` = 0), so the
firmware jumps to address 0, the reset stub. In the emulator that runs the flash bootstrap again and the firmware restarts. The sender
does not control the target or what lies there, so it is a reset, not an entry.

Fuzzing (`emu/fuzz`, 2026-12-23): 11 million random control transfers with their data stages, and 420 sessions that change
webcam and microphone settings and switch the streams while the firmware runs with its interrupts. No other wild jump, no store outside the
stack, the packet RAM and the USB, video and heap-bookkeeping variables, no division by zero, no fault. The remaining endings are a wait for the microphone hardware
(`0x0202c358`), which the emulator does not model. Not covered: anything that depends on the real controller, on timing, or on an interrupt inside a handler;
a store to a wrong place within those same variables would not be noticed.

## A missing length check, in the JPEG header parser

`0x0203c4dc` allocates 1024 bytes for the tables. For each Huffman table it sums the 16 code counts of the file and copies that many
bytes (`0x0203c80c..0x0203c830`) with no upper limit: up to 4080 bytes into a 162-byte area at offset 472 or 634. A malformed picture therefore
overwrites heap memory after the buffer (seen in the emulator, `vpc-usbfuzz jpeg`:
with 4080 symbols the last byte lands at offset 4713 of the 1024). The parser is also reached by the picture-display and photo-print code, so probably with files from the card.
Whether this can be turned into running code is **not established**: the heap keeps its bookkeeping elsewhere (`0x02038960`), so
it depends on what lies after the buffer. It needs a card, so it is no help for card-less entry; its interest would be starting a
program from the card on the stock firmware, without a flash write.
