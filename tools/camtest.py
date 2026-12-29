#!/usr/bin/env python3
"""Run a test on the camera from the computer: press its keys, wait for lines of its log, take pictures of its screen. No root.

    .venv/bin/python tools/camtest.py test.cam
    .venv/bin/python tools/camtest.py "key SHUTTER" "wait-log written 20" "shot after.png"
    .venv/bin/python tools/camtest.py --emulator rust-sdk/camera-app/build/camera.elf [--emu "--sensors ..."] test.cam

A step per argument, or per line of a file (# starts a comment):

    launch FILE.elf           start a program (tools/ramlaunch.py, which needs the USB broker)
    key KEY [SECONDS]         press and let go (0.2 s); KEY: UP DOWN BACK M SHUTTER PRINT POWER, several as UP+PRINT
    hold KEY SECONDS          as key, for as long as that
    release                   let every key go
                              POWER held 0.8 s or more switches a camera off: refused, unless --may-switch-off, or --home BUILD is given
                              and the program running is another one (started from that one, POWER held goes back to it)
    wait-log TEXT [SECONDS]   until the log has TEXT, after what the last wait-log found (10 s)
    sleep SECONDS
    shot NAME.png             what the program last sent to the screen, 320 x 240 (in --out)
    log [NAME]                print the log so far, or write it
    info                      what is running
    stay [SECONDS]            the camera application in its menu, not the program that starts by itself (APPS/autostart.elf): restarts what is running
                              and holds PRINT for the application, which waits up to a second for it. A program that does not answer: restart
                              the camera by hand meanwhile (60 s)
    handover [ANSWER]         ask the program for the card, read and write; ANSWER: what it must say (ok, filming, printing, webcam)
    give-back                 say that this computer is done with the card (unmounted, not ejected: an eject says so by itself)
    wait-card [SECONDS]       until the program has its card again (120 s)
    put FILE... DIR           copy files to the card and compare them (tools/camput.py); not in the emulator

It ends with PASS (exit 0) or FAIL (exit 1) at the first step that fails; the log goes to --out/camera.log either way.
Any program made with apx since 2026-12-24 will do: see rust-sdk/apx/src/remote.rs. A key is let go
by the camera itself when its time is over, whether or not this tool is still there.
"""
import argparse, json, os, shlex, struct, subprocess, sys, time, zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))

KEYS = ('UP', 'DOWN', 'BACK', 'M', 'SHUTTER', 'PRINT', 'POWER')     # bit n: rust-sdk/apx/src/keys.rs, Key::ALL
INFO, LOG, SYSTEM, KEY, SHOT, PIXELS, HANDOVER = 0, 4, 7, 32, 33, 34, 35
PROGRAM, ASKED, COMPUTER = 0, 1, 2          # HANDOVER's answer: rust-sdk/apx/src/usblink.rs
REFUSED = {10: 'filming', 11: 'printing', 12: 'webcam', 13: 'this program does not hand its card over'}
PICTURE = 320 * 240 * 3 // 2
MOST_MS = 10_000


class Failed(Exception):
    pass


class Gone(Exception):
    """The camera did not answer (it may be leaving the bus and coming back)."""


class Camera:
    """The camera on the cable: vendor requests on endpoint 0, in whatever USB mode it is."""
    def __init__(self):
        import apxd                                                 # sets pyusb up
        self.apxd, self.device = apxd, None

    def find(self):
        usb = self.apxd.usb
        links = ((0x3319, 'JT5295 SDK Debug'),) + self.apxd.CONTROL_LINKS
        for product_id, product in links:
            for device in usb.core.find(find_all=True, idVendor=0x1908, idProduct=product_id):
                try:
                    if device.product == product:
                        return device
                except (usb.core.USBError, ValueError):
                    pass
        return None

    def exchange(self, request, sequence):
        usb = self.apxd.usb
        try:
            self.device = self.device or self.find()
            if self.device is None:
                raise Gone('no camera of ours on the bus')
            self.device.ctrl_transfer(0x40, self.apxd.VENDOR_REQUEST, 0, 0, request, 2000)
            return bytes(self.device.ctrl_transfer(0xc0, self.apxd.VENDOR_REQUEST, 0, 0, 24 + 4096, 2000))
        except (usb.core.USBError, ValueError, OSError) as exc:
            self.drop()
            raise Gone(str(exc)) from exc

    # the clock of the steps' waits
    now, sleep = staticmethod(time.monotonic), staticmethod(time.sleep)

    def drop(self):
        if self.device is not None:
            self.apxd.usb.util.dispose_resources(self.device)
            self.device = None

    close = drop


class Emulator:
    """vpcemu with --usb-pipe in the camera's place. It runs only while something is asked of it or waited for, and the clock is its own: the steps
    take what this computer needs for them, not the time they say."""
    def __init__(self, program, extra, out):
        self.log = open(out / 'emulator.log', 'w')
        command = [str(ROOT / 'emu/target/release/vpcemu'), str(program), '--usb', str(out / 'emu-usb'), '--usb-reader', '--usb-pipe', *extra]
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log, text=True)
        self.time = 0.0

    def tell(self, line):
        """The answers that came meanwhile."""
        answers = []
        try:
            self.process.stdin.write(line + '\n')
            self.process.stdin.flush()
        except OSError:
            raise Failed('the emulator ended (see emulator.log)') from None
        for line in self.process.stdout:
            if line.startswith('@R '):
                answers.append(bytes.fromhex(line[3:].strip()))
            elif line.startswith('@T '):
                self.time = float(line[3:])
                return answers
        raise Failed('the emulator ended (see emulator.log)')

    def now(self):
        return self.time

    def sleep(self, seconds):
        self.tell(f'wait {seconds}')

    def exchange(self, request, sequence):
        for answer in self.tell(request.hex()):         # (a LOG asked again loses what the first one took from the ring)
            if answer[:4] == b'APXD' and struct.unpack_from('<I', answer, 8)[0] == sequence:
                return answer
        raise Gone('the emulator did not answer')

    def close(self):
        try:
            self.process.stdin.close()
            self.process.wait(timeout=20)
        except (OSError, subprocess.TimeoutExpired):
            self.process.kill()
        self.log.close()


def png(nv21):
    """The screen's NV21 (full-range BT.601, V first) as a PNG."""
    clamp = lambda v: 0 if v < 0 else 255 if v > 255 else v
    rows = bytearray()
    for y in range(240):
        rows.append(0)
        chroma = 320 * 240 + 320 * (y // 2)
        for x in range(320):
            luma, v, u = nv21[320 * y + x], nv21[chroma + (x & ~1)] - 128, nv21[chroma + (x | 1)] - 128
            rows += bytes((clamp(round(luma + 1.402 * v)), clamp(round(luma - 0.344136 * u - 0.714136 * v)), clamp(round(luma + 1.772 * u))))
    chunk = lambda kind, data: struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 320, 240, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(bytes(rows), 9)) + chunk(b'IEND', b'')


class Test:
    def __init__(self, camera, out):
        self.camera, self.out = camera, out
        self.sequence, self.text, self.found = 0, '', 0
        self.home, self.may_switch_off = None, False

    def request(self, operation, address=0, length=0, patience=10.0):
        """The answer's payload. A camera that is away is waited for."""
        end, tries = self.camera.now() + patience, 0
        while True:
            self.sequence = (self.sequence + 1) & 0xffffffff
            frame = struct.pack('<4sBBBBIIII', b'APXD', 1, operation, 0, 1, self.sequence, address, length, 0)
            try:
                answer = self.camera.exchange(frame, self.sequence)
                if len(answer) < 24 or answer[:16] != frame[:16]:
                    raise Gone('an answer to something else')
                size, status = struct.unpack_from('<II', answer, 16)
                if status:
                    raise Failed(f'the camera refused request {operation} (status {status}): does the program have apx\'s usblink?')
                return answer[24:24 + size]
            except Gone as exc:
                tries += 1
                if self.camera.now() > end and tries > 1:
                    raise Failed(f'the camera does not answer: {exc}') from None
                self.camera.sleep(0.2)

    def poll(self, patience=10.0):
        while True:
            piece = self.request(LOG, length=4096, patience=patience)
            self.text += piece.decode('utf-8', 'replace')
            if len(piece) < 2048:
                return

    def wait(self, seconds):
        end = self.camera.now() + seconds
        while True:
            left = end - self.camera.now()
            if left <= 0:
                return
            self.camera.sleep(min(0.2, left))
            self.poll()

    def keys(self, names):
        bits = 0
        for name in names.upper().split('+'):
            if name not in KEYS:
                raise Failed(f'no key {name!r} ({" ".join(KEYS)})')
            bits |= 1 << KEYS.index(name)
        return bits

    def hold(self, bits, seconds):
        left = int(seconds * 1000)
        while left > 0:
            now = min(left, MOST_MS)
            self.request(KEY, bits, now)
            # asked again before it runs out, for a hold longer than one request's
            self.wait((now - 1000 if left > now else now) / 1000)
            left -= now - 1000 if left > now else now
        self.wait(0.15)         # the program sees it go before the next step

    def shot(self, path):
        for _ in range(100):
            state = self.request(SHOT)[0]
            if state == 1:
                break
            if state == 2:
                raise Failed('the program has sent no picture to the screen by a way apx follows')
            if state == 3:
                raise Failed('no memory on the camera for a picture')
            self.camera.sleep(0.05)
        else:
            raise Failed('the screen is drawn all the time: no picture')
        data = bytearray()
        while len(data) < PICTURE:
            piece = self.request(PIXELS, len(data), min(4096, PICTURE - len(data)))
            if not piece:
                raise Failed('the picture was lost on the way')
            data += piece
        path.write_bytes(png(data))

    def card(self, ask=False, patience=10.0):
        return self.request(HANDOVER, int(ask), patience=patience)[0]

    def given(self):
        """How many times the program has given the card: it may have it back before anyone asks."""
        return self.request(HANDOVER, 0)[1]

    def give_back(self):
        self.request(HANDOVER, 2)

    def wait_card(self, state, seconds, what):
        end = self.camera.now() + seconds
        while True:
            now = self.card(patience=max(1.0, end - self.camera.now()))
            if now == state:
                return
            if self.camera.now() > end:
                raise Failed(f'{what} (after {seconds:g} s)')
            self.wait(0.2)

    def handover(self, expected='ok'):
        given = self.given()
        answer = self.card(ask=True)
        said = REFUSED.get(answer, 'ok')
        if said != expected:
            raise Failed(f'the program answers {said!r}, not {expected!r}')
        if said == 'ok' and answer != COMPUTER:
            end = self.camera.now() + 20
            while (now := self.card()) != COMPUTER and self.given() == given:
                if now == PROGRAM and self.given() == given or self.camera.now() > end:
                    raise Failed('the program could not give the card (see its log)')
                self.camera.sleep(0.1)

    def stay(self, seconds):
        """Until the application says that it stays in its menu. PRINT goes to no other program."""
        def restart():
            try:
                self.request(SYSTEM, 4, patience=0)
                print('  what is running is asked to restart', flush=True)
            except Failed:
                print('  nothing answers: waiting for the camera to restart', flush=True)
        if not isinstance(self.camera, Emulator):       # there the program has just begun
            restart()
        end, seen, since, pressed = self.camera.now() + seconds, '', None, False
        while self.camera.now() < end:
            self.sequence = (self.sequence + 1) & 0xffffffff
            ask = lambda operation, address, length: struct.pack('<4sBBBBIIII', b'APXD', 1, operation, 0, 1, self.sequence, address, length, 0)
            try:
                piece = self.camera.exchange(ask(LOG, 0, 4096), self.sequence)[24:].decode('utf-8', 'replace')
                self.text += piece
                # the log of each start begins afresh
                seen = piece if 'camera: starting: the card' in piece else seen + piece
                if 'autostart: skipped' in seen or 'autostart: no APPS/' in seen or 'autostart: not after' in seen:
                    self.request(KEY, 0x7f, 0)
                    print('  the application stays in its menu:', next(l for l in reversed(seen.splitlines()) if 'autostart: ' in l), flush=True)
                    return
                pressed = pressed and 'leaving for a program' not in seen
                # a log fetched as the camera leaves the bus is lost with it; a disk is what the application becomes in its menu
                if pressed and getattr(getattr(self.camera, 'device', None), 'product', '') == 'JT5295 SDK Mass Storage':
                    self.request(KEY, 0x7f, 0)
                    print('  the application stays in its menu (its log line was lost on the way)', flush=True)
                    return
                if 'camera: starting: the card' in seen and 'leaving for a program' not in seen:
                    pressed = True
                    self.camera.exchange(ask(KEY, 1 << KEYS.index('PRINT'), 1500), self.sequence)
                    since = None
                elif since is None:
                    since = self.camera.now()
                elif self.camera.now() - since > 3:      # another program: it came too late, or that one is slow to go
                    restart()
                    since, pressed = None, False
            except Gone:
                seen, since = '', None
            self.camera.sleep(0.01)
        raise Failed(f'the application was not seen starting within {seconds:g} s')

    def may_hold_power(self):
        running = json.loads(self.request(INFO)).get('build_id')
        if not self.home or running == self.home:
            raise Failed(f'POWER held that long would switch the camera off (running: build {running}): --may-switch-off, '
                         'or --home BUILD with the build of the program it should come back to')

    def step(self, words):
        what, args = words[0], words[1:]
        if what == 'launch' and len(args) == 1:
            if isinstance(self.camera, Emulator):
                raise Failed('launch is for the camera: give the program with --emulator')
            self.camera.close()
            done = subprocess.run([sys.executable, str(ROOT / 'tools/ramlaunch.py'), args[0]])
            if done.returncode:
                raise Failed('the launch failed')
            self.request(INFO, patience=30)
        elif what in ('key', 'hold') and len(args) in (1, 2) and (what == 'key' or len(args) == 2):
            bits, seconds = self.keys(args[0]), float(args[1]) if len(args) == 2 else 0.2
            if bits >> KEYS.index('POWER') & 1 and seconds >= 0.8 and not self.may_switch_off:
                self.may_hold_power()
            self.hold(bits, seconds)
        elif what == 'release' and not args:
            self.request(KEY, 0x7f, 0)
        elif what == 'sleep' and len(args) == 1:
            self.wait(float(args[0]))
        elif what == 'wait-log' and len(args) in (1, 2):
            text, seconds = args[0], float(args[1]) if len(args) == 2 else 10.0
            end = self.camera.now() + seconds
            while True:
                self.poll(patience=max(1.0, end - self.camera.now()))
                at = self.text.find(text, self.found)
                if at >= 0:
                    self.found = at + len(text)
                    return
                if self.camera.now() > end:
                    raise Failed(f'no {text!r} in the log within {seconds:g} s')
                self.camera.sleep(0.1)
        elif what == 'shot' and len(args) == 1:
            self.shot(self.out / args[0])
        elif what == 'log' and len(args) <= 1:
            self.poll()
            if args:
                (self.out / args[0]).write_text(self.text)
            else:
                print(self.text, end='')
        elif what == 'handover' and len(args) <= 1:
            self.handover(*args)
        elif what == 'give-back' and not args:
            self.give_back()
        elif what == 'wait-card' and len(args) <= 1:
            self.wait_card(PROGRAM, float(args[0]) if args else 120.0, 'the program has not got its card back')
        elif what == 'put' and len(args) >= 2:
            if isinstance(self.camera, Emulator):
                raise Failed('put needs the camera: the emulator has no disk for this computer')
            import camput
            camput.put(self, args[:-1], args[-1])
        elif what == 'stay' and len(args) <= 1:
            self.stay(float(args[0]) if args else 60.0)
        elif what == 'info' and not args:
            print(json.loads(self.request(INFO)))
        else:
            raise Failed('no such step (camtest.py --help)')


def steps(arguments):
    """(where, words) of every step: of the files among the arguments, and the other arguments themselves."""
    for argument in arguments:
        path = Path(argument)
        lines = path.read_text().splitlines() if ' ' not in argument and path.is_file() else [argument]
        for number, line in enumerate(lines, 1):
            words = shlex.split(line, comments=True)
            if words:
                yield (f'{path.name}:{number}' if len(lines) > 1 else 'step'), words


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('steps', nargs='+', help='files of steps, or steps')
    parser.add_argument('--out', type=Path, default=Path('camtest-out'), help='where pictures and logs go (camtest-out)')
    parser.add_argument('--emulator', type=Path, metavar='NAME.elf', help='run in the emulator, not on the camera')
    parser.add_argument('--may-switch-off', action='store_true', help='allow POWER held 0.8 s or more')
    parser.add_argument('--home', metavar='BUILD', help='allow it too while the program running is not this build')
    parser.add_argument('--emu', default='', help='more options for the emulator, in one string')
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    plan = list(steps(args.steps))
    if args.emulator:
        camera = Emulator(args.emulator, shlex.split(args.emu), args.out)
    else:
        camera = Camera()
    test = Test(camera, args.out)
    test.home, test.may_switch_off = args.home, args.may_switch_off
    failure = None
    try:
        for where, words in plan:
            print(f'{where}: {shlex.join(words)}', flush=True)
            test.step(words)
    except (Failed, ValueError) as exc:
        failure = f'{where}: {shlex.join(words)}: {exc}'
    except KeyboardInterrupt:
        failure = 'interrupted'
    finally:
        if not isinstance(camera, Emulator) or camera.process.poll() is None:
            try:
                test.request(KEY, 0x7f, 0, patience=1)
                test.poll(patience=1)
            except Failed:
                pass
        camera.close()
        (args.out / 'camera.log').write_text(test.text)
    if failure:
        print(f'FAIL {failure}\n     log: {args.out / "camera.log"}')
        sys.exit(1)
    print(f'PASS ({len(plan)} steps; log and pictures in {args.out})')


if __name__ == '__main__':
    main()
