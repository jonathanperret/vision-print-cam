#!/usr/bin/env python3
"""Run the first-light payload (probe/build/lcdprobe.bin) in the emulator with the register operations of tools/lcdprobe.py.

    python3 emu/tools/run_lcdprobe.py [--after 20] [--out emu/shots/lcdprobe.png] [--window]

tools/lcdprobe.py itself is loaded and its own functions (panel_table, snapshot, init_and_draw) are called, so the operations
are the ones the real camera gets. Its USB layer is never loaded: a stand-in module named camusb is put in its place, and the
"camera" is ./vpcemu in loader mode, driven over a pipe. Nothing here touches USB or the real camera.
"""
import argparse, hashlib, importlib.util, subprocess, sys, time, types
from pathlib import Path

EMU = Path(__file__).resolve().parent.parent
ROOT = EMU.parent


class Bot:
    """The four things lcdprobe.py asks of camusb.Cam once the loader is up."""

    def __init__(self, window):
        self.window = window
        self.p = subprocess.Popen([str(EMU / 'vpcemu'), 'loader'] + ([] if window else ['--headless']),
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def ask(self, line):
        self.p.stdin.write(line + '\n')
        self.p.stdin.flush()
        reply = self.p.stdout.readline().strip()
        if reply in ('error', 'timeout') or not self.p.stdout:
            raise RuntimeError(f'emulator: {line[:40]!r} -> {reply!r}')
        return reply

    def sram_write(self, address, data):
        self.ask(f'w {address:x} {bytes(data).hex()}')

    def rom_read(self, address, length):
        return bytes.fromhex(self.ask(f'r {address:x} {length:x}'))

    def launch(self, entry, param):
        reply = self.ask(f'call {entry:x} {param:x}')
        if reply != 'ok':
            raise RuntimeError(f'payload did not return: {reply}')
        return bytes(24)

    def sleep(self, seconds):
        self.ask(f'sleep {int(seconds * 1000):x}')

    def shot(self, path):
        self.ask(f'shot {path}')

    def close(self):
        self.p.stdin.write('quit\n')
        self.p.stdin.close()
        self.p.wait()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--after', default='', help='hex command bytes sent after the panel table, as in tools/lcdprobe.py')
    parser.add_argument('--out', default=str(EMU / 'shots' / 'lcdprobe.png'))
    parser.add_argument('--window', action='store_true', help='keep the picture in a window afterwards')
    args = parser.parse_args()

    stand_in = types.ModuleType('camusb')                 # never the real one: that would load pyusb
    stand_in.ROM_BASE = 0x00100000
    stand_in.sha = lambda data: hashlib.sha256(data).hexdigest()
    stand_in.Error = RuntimeError
    sys.modules['camusb'] = stand_in
    spec = importlib.util.spec_from_file_location('lcdprobe', ROOT / 'tools' / 'lcdprobe.py')
    probe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(probe)

    bot = Bot(args.window)
    clock = types.SimpleNamespace(sleep=bot.sleep, monotonic=time.monotonic, strftime=time.strftime)
    probe.time = clock                                    # its waits become emulated time
    table = probe.panel_table()
    payload = probe.PAYLOAD.read_bytes()
    print(f'payload {len(payload)} bytes, panel table {len(table)} entries')
    bot.sram_write(probe.ENTRY, payload)
    assert bot.rom_read(probe.ENTRY, len(payload)) == payload
    probe.snapshot(bot, 'before')
    probe.init_and_draw(bot, table, list(bytes.fromhex(args.after)))
    probe.snapshot(bot, 'after')
    bot.shot(args.out)
    print(f'screenshot: {args.out}')
    print('operations:', sum(step.get('ops', 0) for step in probe.log['steps']))
    bot.close()


if __name__ == '__main__':
    main()
