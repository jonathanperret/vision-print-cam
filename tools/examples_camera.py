#!/usr/bin/env python3
"""Runs the assembler examples of the hardware reference (docs/hardware) on the camera, over USB.

    .venv/bin/python tools/examples_camera.py --out DIR NAME...    these tests
                                            (tools/examples/camera.py)
    .venv/bin/python tools/examples_camera.py --build NAME...      only build them; no camera
    .venv/bin/python tools/examples_camera.py --list               their names, and what each needs

The examples are taken from the pages and built as tools/examples.py does (read its top first). Each
is put in the RAM by the BootROM's loader and called. Behind it stands code of the test's own that
keeps the results in the RAM and goes back to the loader, which then reads them. An example that
hangs is ended by the watchdog, if it does not feed it: the camera then starts what is in its flash,
and the next test goes on from there.

It needs the USB broker (cargo vpc broker), the camera on, and one's turn with it
(tools/camqueue). Nothing is written to the flash or the card.
"""
import contextlib
import importlib.util
import io
import struct
import sys
import tempfile
import time
import traceback
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import camusb as U
import examples as X
import ramlaunch as L

OUT, MARK = X.OUT_AT, 0x600df00d

# `out N, reg` as in tools/examples.py; `done` stores the mark that says the end was reached, writes
# those words back from the data cache, and goes back to the loader by the steps of soc/boot.md,
# "Back to the loader", written here once more so that the example of that page can be a test too.
# All it needs is r0 = 0 and code in the RAM; the CPU may be at 96 or 144 MHz.
HARNESS = f'''
    .macro out n, reg
    l.movhi r31, {OUT >> 16:#x}
    l.sw    4*\\n(r31), \\reg
    .endm
    .macro done
    l.j     harness_done
    .endm
    .macro keep_results
    li      r3, {MARK:#x}
    l.movhi r31, {OUT >> 16:#x}
    l.sw    0x40(r31), r3
    wr      DCACHE_LEN, 15
    wr      DCACHE_WBADR, {OUT:#x}
    .endm
'''
BACK = '''
harness_done:
    keep_results
    clrb    USB0_POWER, USB0_POWER_SOFTCONN
    li      r5, 100
1:  wr      WDT_CON, WDT_CON_FEED | 5
    li      r4, 24000
2:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    2b
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    1b
    clrb    CPU_SR, CPU_SR_IE50 | CPU_SR_IE80 | CPU_SR_VBEN
    wr      PIC_IE, 0
    clrb    USBPHY_CON, 0x000c0005
    setb    USB1_04, 8
    wr      TMR0_CON, 0x721
    wr      TMR0_PR, 0x3fff
    li      r5, 0x0b71b000
    l.addi  r6, r0, 0x1623
    l.jal   harness_clock
    clrb    DCACHE_CON, DCACHE_CON_EN
    clrb    ICACHE_CON, ICACHE_CON_EN
    li      r1, 0x4f6c
    li      r3, 0x0010385c
    l.jr    r3
    .balignl 32, 0x15000000
harness_clock:
    l.mtspr r0, r5, PLL1_RATE
    l.mtspr r0, r6, PLL1_CON
    l.addi  r4, r0, 500
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9
'''


class Built(Exception):
    """--build: the first run of a test is built, and that is all."""


class Camera:
    """The loader of the camera, taken anew after each program."""

    def __init__(self):
        self.cam, self.rom, self.held = U.Cam(), U.reference_rom(), False

    def loader(self, seconds=8):
        """The loader, however the camera is now: in it, or in a program of ours (after a reset)."""
        if self.held:
            try:
                self.cam.inquiry()
                return
            except U.Error:
                self.cam.release()
                self.held = False
        until = time.monotonic() + 40
        while True:
            try:
                if L.from_running_image(self.cam):
                    break
                self.cam.wait_loader(self.rom, seconds)
                break
            except U.Error:
                self.cam.release()
                if time.monotonic() > until:
                    raise
        self.held = True

    def write(self, address, data):
        L.write(self.cam, address, data, 'piece')

    def read(self, address, length):
        return self.cam.read_all(address, length)

    def call(self, entry):
        """Starts the code and lets the loader go: the code detaches USB, so no answer comes."""
        with contextlib.suppress(U.UsbError):
            self.cam.cmd(bytes([0xCB]) + struct.pack('<III', U.ROM_FN, X_RAM, entry) + b'\xff' * 3,
                         16, timeout=1500)
        self.cam.release()
        self.held = False


X_RAM = L.RAM_BASE


class CameraTest(X.Test):
    """A Test whose runs are on the camera. The same source, the same arguments --ram and --dump."""

    def __init__(self, name, blocks, folder, camera):
        super().__init__(name, blocks, folder, False)
        self.camera, self.notes = camera, []

    def note(self, text):
        self.notes.append(text)

    def macros(self):
        text = self.block(X.STARTUP)
        return text.partition('    .section .text\n')[0] + HARNESS

    def fragment(self, parts, end='    done\n'):
        start = self.block(X.STARTUP)
        return start + HARNESS + ''.join(self.part(p) for p in parts) + end + BACK

    def emu(self, args, seconds=0.5, out=True):
        return self.on_camera(args, seconds)

    def on_camera(self, args, seconds=0.5, back=True, reads=()):
        """Loads the pieces, calls the entry, waits for the loader and reads the results. `back`:
        the program must come back by itself; else a reset is expected. `reads`: (address, length)
        read whatever happened."""
        pieces, dumps, zero, entry = [], [], [], 0x02000000
        args = [str(a) for a in args]
        for flag, value in zip(args, args[1:]):
            if flag == '--ram':
                at, name = value.split(':')
                pieces.append((int(at, 16), self.file(name)))
            elif flag == '--dump':
                at, length, name = value.split(':')
                dumps.append((int(at, 16), int(length, 16), name))
                zero.append((int(at, 16), bytes(int(length, 16))))
            elif flag == '--entry':
                entry = int(value, 16)
        if self.camera is None:
            raise Built
        given = [(a, a + len(d)) for a, d in pieces]
        zero = [(a, d) for a, d in zero if not any(a < e and b < a + len(d) for b, e in given)]
        with contextlib.redirect_stdout(io.StringIO()) as said:
            try:
                self.camera.loader()
                for at, data in zero + [(OUT, bytes(0x50))] + pieces:
                    self.camera.write(at, data.ljust(-(-len(data) // 4) * 4, b'\0'))
                started = time.monotonic()
                self.camera.call(entry)
                time.sleep(max(0, seconds - 0.5))
                self.camera.loader(seconds=12)
                took = time.monotonic() - started
                kept = self.camera.read(OUT, 0x50)
                for at, length, name in dumps:
                    self.write(name, self.camera.read(at, length))
                more = [self.camera.read(at, length) for at, length in reads]
            finally:
                self.runs += 1
                (self.folder / f'usb{self.runs}.txt').write_text(said.getvalue())
        result = X.Result('', self.folder)
        result.words = list(struct.unpack('<16I', kept[:64]))
        result.took, result.reads = took, more
        result.came_back = struct.unpack('<I', kept[64:68])[0] == MARK
        if back and not result.came_back:
            raise X.Failure(f'the end was not reached; words {[hex(w) for w in result.words]}')
        self.ran += [b for b in self.built if b not in self.ran]
        return result

    def file(self, name):
        return (self.folder / name).read_bytes()


def main():
    args = sys.argv[1:]
    out = None
    if '--out' in args:
        i = args.index('--out')
        out = Path(args[i + 1]).resolve()
        del args[i:i + 2]
    spec = importlib.util.spec_from_file_location('camera_tests', X.HERE / 'camera.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    tests = {n[5:].replace('_', '-'): f for n, f in vars(module).items() if n.startswith('test_')}
    if '--list' in args or not args:
        for n, f in tests.items():
            print(f'{n:22} {(f.__doc__ or "").strip().splitlines()[0] if f.__doc__ else ""}')
        return 0
    build = '--build' in args
    args = [a for a in args if a != '--build']
    for n in args:
        if n not in tests:
            sys.exit(f'no test {n}; there are: {" ".join(tests)}')
    blocks = X.read_blocks()
    X.load_entries(blocks)
    X.TOP = out or Path(tempfile.mkdtemp(prefix='examples-camera-')).resolve()
    X.TOP.mkdir(parents=True, exist_ok=True)
    camera, failed = None if build else Camera(), 0
    for n in args:
        t = CameraTest(n, blocks, X.TOP / n, camera)
        try:
            tests[n](t)
        except Built:
            pass
        except (X.Failure, U.Error) as e:
            t.failures.append(f'{type(e).__name__}: {e}')
        except Exception:
            t.failures.append(traceback.format_exc())
        failed += bool(t.failures)
        print(f'{"FAIL" if t.failures else "ok  "}  {n}', flush=True)
        for x in t.failures + t.notes:
            print('      ' + x.replace('\n', '\n      '), flush=True)
    if camera:
        camera.cam.release()
    print(f'{len(args)} tests, {failed} failed. The files: {X.TOP}')
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
