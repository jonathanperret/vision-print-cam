#!/usr/bin/env python3
"""Build an AVI that launches a full .APX image via the stock-firmware video-frame overflow.

    python3 mklaunch.py OUT.avi APX [--clean-sp] [--no-timer-retry] [--on-play]

--on-play puts the launch on a later frame so it fires when the clip is PLAYED, not when the Play
Back page opens (which only previews frame 0); valid filler frames surround it.  See mkcodelaunch.py.

Instead of inserting a tiny bit of code, this lays the whole RAM image of an .APX into the AVI
frame so the overflow deposits it across RAM, then jumps to its entry.  Reuses the self-addressing
"cookie" fill and the OpenRISC Asm class from the code-launch builder (mkcodelaunch.py).  Ran on
the camera 2026-12-23: a crafted AVI booted the full Rust `demo` (menu + keys), which also solves
the screen -- see ../video-codelaunch.md.

The launch stub normalises the SDK clock-init preconditions before jumping.  The timer control SPR
0x9800 is in the 32 kHz domain and silently DROPS a single write on real silicon (the first camera
attempt rebooted ~1-2 s in: the demo bailed to apx_watchdog_reset because clock-init saw the stock
0x3809), so the stub does the SDK's own write-poll-until-readback-0x721 retry loop (clock.c
apx_clock_prepare_spi), feeding the watchdog.  The emulator accepts the write instantly, so emu
cannot exercise the retry -- the retry was validated only on the camera.
"""
import importlib.util
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent          # <repo>/re/video
REPO = HERE.parent.parent                        # <repo>

# import the code-launch builder (Asm, avi, _spr, constants) living next to this file
spec = importlib.util.spec_from_file_location('mkcodelaunch', HERE / 'mkcodelaunch.py')
mkx = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mkx)

# import the APX parser from the repo tools
sys.path.insert(0, str(REPO / 'tools'))
import ramlaunch  # noqa: E402  (provides load_apx)

FRAME_BUFFER = mkx.FRAME_BUFFER      # 0x02151e00
PAYLOAD_AT   = mkx.PAYLOAD_AT        # 0x02151e08
RAM_END      = mkx.RAM_END           # 0x02400000
CODE_ADDR    = mkx.CODE_ADDR         # 0x02152000  (stub lands here)
RETURN_SLOT  = mkx.RETURN_SLOT       # 0x023ffeac


class Asm2(mkx.Asm):
    """mkcodelaunch's Asm plus two ops the retry loop needs (sfeq, sub)."""
    def sfeq(s, a, b):      s._e(lambda pc: (0x39 << 26) | (0 << 21) | (a << 16) | (b << 11))
    def sub(s, d, a, b):    s._e(lambda pc: (0x38 << 26) | (d << 21) | (a << 16) | (b << 11) | 2)


def launch_stub(entry, clean_sp=False, mask_ints=True, fix_timer=True, timer_retry=True):
    """OpenRISC stub at CODE_ADDR that normalises the clock preconditions then jumps to the image.

    mask_ints: clear TEE|IEE (SPR 0x18 bits 1,2).  The stock firmware leaves external interrupts on
    and its sources live, but the image's crt0 installs its own vector 0x50 only later in
    apx_runtime_init; a stock interrupt in that window would vector through a stale handler.  The
    image re-enables interrupts itself once ready.

    fix_timer: normalise the hardware timer to what apx_clock_init() demands -- control SPR 0x9800 =
    0x721, period SPR 0x9808 = 0x3fff.  A BootROM launch leaves exactly that; the RUNNING stock
    firmware leaves 0x9800 = 0x3809, which apx_clock_init rejects, so the image bails before main.

    timer_retry: the 0x9800 write is in the 32 kHz domain and is dropped until accepted ~1 ms later,
    so write it in the SDK's loop (up to 768 attempts, each polling readback for ~4 ms via the 0x9804
    counter, feeding the watchdog between).  The single-write form (timer_retry=False) is what
    rebooted the camera.
    """
    s = Asm2()
    if mask_ints:
        s.mfspr(3, 0, 0x18); s.li(4, 0xfffffff9); s.and_(3, 3, 4); s.mtspr(0, 3, 0x18)
    mkx._spr(s, 0x880c, 0x00050005)                      # feed the watchdog up front (stock reload)
    if fix_timer:
        mkx._spr(s, 0x9808, 0x3fff)                      # timer period: plain write
        if timer_retry:
            s.li(16, 768)        # attempts remaining
            s.li(20, 0x721)      # target timer-control value
            s.li(18, 0x3fff)     # 14-bit counter / period mask
            s.li(23, 131)        # ~4 ms in 0x9804 ticks
            s.label('tw_outer')
            s.li(13, 0x9800); s.mtspr(13, 20, 0)                  # write SPR 0x9800 = 0x721
            s.mfspr(17, 0, 0x9804); s.and_(17, 17, 18)            # start = counter & 0x3fff
            s.label('tw_inner')
            s.mfspr(19, 0, 0x9800); s.sfeq(19, 20); s.bf('tw_done')   # readback == 0x721 -> done
            s.mfspr(19, 0, 0x9804); s.and_(19, 19, 18)            # now = counter & 0x3fff
            s.sub(19, 19, 17); s.and_(19, 19, 18)                 # elapsed = (now-start) & 0x3fff
            s.sfltu(19, 23); s.bf('tw_inner')                     # while elapsed < 131: keep polling
            mkx._spr(s, 0x880c, 0x00050005)                       # 4 ms up: feed watchdog
            s.addi(16, 16, -1)                                    # attempts--
            s.sfltu(0, 16); s.bf('tw_outer')                      # while attempts > 0: retry
            s.label('tw_done')
        else:
            mkx._spr(s, 0x9800, 0x721)                   # single write (dropped on hardware)
    if clean_sp:
        s.li(1, 0x022f0000)
    s.jabs(entry)
    s.nop()
    return s.bytes()


def launch_frame(apx_path, clean_sp=False, timer_retry=True, return_slot=None):
    slot = RETURN_SLOT if return_slot is None else return_slot
    _build, entry, ranges = ramlaunch.load_apx(Path(apx_path))

    # 1. cookie fill of [PAYLOAD_AT, RAM_END): word at A holds A
    n = (RAM_END - FRAME_BUFFER - 8) // 4
    words = [PAYLOAD_AT + 4 * k for k in range(n)]

    def off(addr):
        return (addr - PAYLOAD_AT) // 4

    # 2. overlay each range's FULL contents verbatim (zeros where no segment -> BSS)
    for address, contents in ranges:
        assert address >= PAYLOAD_AT and address + len(contents) <= RAM_END
        assert len(contents) % 4 == 0 and address % 4 == 0
        for i in range(len(contents) // 4):
            words[off(address) + i] = struct.unpack('<I', contents[4 * i:4 * i + 4])[0]

    # 3. place the stub at CODE_ADDR
    code = launch_stub(entry, clean_sp, timer_retry=timer_retry)
    assert len(code) % 4 == 0
    for i in range(len(code) // 4):
        words[off(CODE_ADDR) + i] = struct.unpack('<I', code[4 * i:4 * i + 4])[0]

    # 4. bend the redirected return to the stub
    words[off(slot)] = CODE_ADDR

    # sanity: stub region must not collide with any image range
    stub_lo, stub_hi = CODE_ADDR, CODE_ADDR + len(code)
    for address, contents in ranges:
        assert stub_hi <= address or address + len(contents) <= stub_lo, 'stub collides image'
    for address, contents in ranges:
        assert not (address <= slot < address + len(contents)), 'return slot inside image'

    return b''.join(struct.pack('<I', w & 0xffffffff) for w in words), entry, ranges, len(code)


if __name__ == '__main__':
    argv = [a for a in sys.argv[1:] if not a.startswith('-')]
    clean_sp = '--clean-sp' in sys.argv[1:]
    timer_retry = '--no-timer-retry' not in sys.argv[1:]
    if len(argv) != 2:
        sys.exit(__doc__)
    out, apx = argv
    on_play = '--on-play' in sys.argv[1:]
    slot = mkx.RETURN_SLOT_PLAY if on_play else RETURN_SLOT
    frame, entry, ranges, codelen = launch_frame(apx, clean_sp, timer_retry, return_slot=slot)
    # on page open the oversized blob is frame 0; on play it rides a later even frame (buffer A),
    # with valid filler frames so the preview and the earlier frame decode cleanly.
    Path(out).write_bytes(mkx.avi_on_play(frame) if on_play else mkx.avi(frame))
    print(f'wrote {out}  [{"on play, frame %d" % mkx.ON_PLAY_FRAME if on_play else "on page open, frame 0"}]')
    print(f'  entry 0x{entry:08x}, stub at 0x{CODE_ADDR:08x} ({codelen} bytes), return slot 0x{slot:08x}'
          f'{" (clean SP)" if clean_sp else ""}{" [single timer write]" if not timer_retry else " [timer retry]"}')
    for address, contents in ranges:
        print(f'  range 0x{address:08x}..0x{address + len(contents):08x} ({len(contents)} bytes)')
