#!/usr/bin/env python3
"""The camera tests that need nobody and write no flash, in one go. Stops at the first failure and leaves the camera on.

    .venv/bin/python tools/return_tests.py --who owner              on the camera (needs the USB broker, a card, paper)
    .venv/bin/python tools/return_tests.py --dry-run                what would be done; no USB
    .venv/bin/python tools/return_tests.py --emulator               what can be tried of it, in vpcemu

The camera is on, in stock mode or running a program of ours, its card unmounted, nobody touching it. The card gets APPS/camera.elf and
APPS/demo.elf; its other programs stay. For the round trip without camera.elf, camera.elf and launcher.elf are renamed (.aside)
and renamed back afterwards. The steps: romread, the flash's starter from the RAM, tests/tour.cam, the Applications round trip
with camera.elf on the card and without, tests/alarm.py. Each step's log and pictures are in a folder of its own.

Not here: the flash write test and the raw card test, which are run by hand. --from N starts again at step N.
"""
import argparse, datetime, importlib.util, os, re, shlex, shutil, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import camclaim, camtest, program_file
from camtest import Failed

APP = ROOT / 'rust-sdk/camera-app/build/camera.elf'
DEMO = ROOT / 'rust-sdk/demo/build/demo.elf'
ROMREAD = ROOT / 'rust-sdk/romread/build/romread.elf'
ALARM = ROOT / 'rust-sdk/camera-app/tests/alarm.py'
TOUR = ROOT / 'rust-sdk/camera-app/tests/tour.cam'
EMU = '--timer3 --te-ms 16.7 --sensors --dvp --dvp-ms 83 --adc1 812 --paper-sensor present'


class Skip(Exception):
    pass


def build_of(path):
    return program_file.load(path)[1]


class Run:
    def __init__(self, args):
        self.args, self.out = args, args.out
        # the worktree with the flash's starter: this one once it is merged
        here = (ROOT / 'rust-sdk/flashboot').is_dir()
        self.starter = args.starter or (ROOT if here else ROOT.parent / 'vision-print-cam-flash-boot')
        self.rehearsal = args.rehearsal or self.out / 'rehearsal.elf'
        self.camera = self.test = None

    # ---- the camera, or the emulator in its place

    def open(self, folder, program=None, emu=''):
        folder.mkdir(parents=True, exist_ok=True)
        if self.args.emulator:
            camera = camtest.Emulator(program, shlex.split(f'{EMU} {emu}'), folder)
        else:
            camera = camtest.Camera()
        self.camera, self.test = camera, camtest.Test(camera, folder, self.args.who)

    def close(self):
        if self.test:
            try:
                self.test.request(camtest.KEY, 0x7f, 0, patience=1)
                self.test.poll(patience=1)
            except Failed:
                pass
            (self.test.out / 'camera.log').write_text(self.test.text)
            self.camera.close()
            self.camera = self.test = None

    def step(self, *lines):
        for line in lines:
            print(f'    {line}', flush=True)
            self.test.step(shlex.split(line))

    def start(self, folder, program, emu='', check=True):
        """The program running, just started."""
        self.close()
        self.open(folder, program, emu)
        if not self.args.emulator:
            camclaim.take(self.args.who, 'return_tests.py')
            self.step(f'launch {shlex.quote(str(program))}')
        if check:
            self.expect_build(program)

    def expect_build(self, program):
        import json
        running = json.loads(self.test.request(camtest.INFO, patience=30)).get('build_id')
        if running != build_of(program):
            raise Failed(f'running build {running}, not {program.name} {build_of(program)}')

    # ---- the card, through the running camera application

    def card(self, work):
        """work(mount, APPS folder) with the card mounted here; then it is mounted afresh, checked by what work returned, and given back."""
        import camput
        self.test.handover()
        end = time.monotonic() + 60
        while not (found := camput.find_disk()):
            if time.monotonic() > end:
                raise Failed('no writable disk of the camera appeared')
            time.sleep(0.5)
        whole, volume = found
        ejected = False
        try:
            check = work(camput.mounted(volume))
            camput.diskutil('unmountDisk', whole)
            check(camput.mounted(volume))
            camput.diskutil('eject', whole)
            ejected = True
        finally:
            if not ejected:
                camput.diskutil('eject', whole, check=False)
        self.test.wait_card(camtest.PROGRAM, 30, 'the program has not taken the card back')

    def put_programs(self):
        import camput
        listed = []

        def work(mount):
            camput.copy(mount, [APP, DEMO], Path('APPS'))

            def check(mount):
                camput.compare(mount, [APP, DEMO], Path('APPS'))
                camput.tidy(mount / 'APPS', [APP.name, DEMO.name])
                listed.extend(names(mount))
            return check
        self.card(work)
        return listed

    def rename(self, pairs):
        listed = []

        def work(mount):
            apps = mount / 'APPS'
            for old, new in pairs:
                if (apps / old).exists():
                    (apps / old).replace(apps / new)

            def check(mount):
                for old, new in pairs:
                    if (mount / 'APPS' / old).exists():
                        raise Failed(f'APPS/{old} is still there')
                listed.extend(names(mount))
            return check
        self.card(work)
        return listed

    # ---- the steps

    def romread(self, folder):
        self.start(folder, ROMREAD)
        self.step('wait-log "romread: finished" 60', 'sleep 1', 'shot romread.png')
        at = re.search(r'romread: the bytes: (\d+) times (0x[0-9a-f]+) at (0x[0-9a-f]+)', self.test.text)
        if not at:
            raise Failed('the log does not say where the bytes are')
        if self.args.emulator:
            return 'read in the emulator, whose ROM is our dump'
        count, size, address = int(at[1]), int(at[2], 16), int(at[3], 16)
        self.close()
        done = subprocess.run([sys.executable, str(ROOT / 'tools/apxd.py'), 'read', f'{address:x}', f'{count * size:x}', str(folder / 'rom.bin')],
                              capture_output=True, text=True)
        if done.returncode:
            raise Failed(f'the bytes were not read: {done.stderr.strip()[-200:]}')
        return 'the bytes are in rom.bin; read the crc lines of the log'

    def build_starter(self):
        flashboot = self.starter / 'rust-sdk/flashboot'
        touch = f'touch {shlex.quote(str(flashboot / "src/main.rs"))}'
        return [(f'{touch} && cargo build --features from-ram', flashboot),
                (f'python3 {shlex.quote(str(flashboot / "rehearsal.py"))} {shlex.quote(str(APP))} {shlex.quote(str(self.rehearsal))}', self.starter),
                (f'{touch}; tools/vpc/target/release/vpc build flashboot', self.starter)]

    def starter_step(self, folder):
        if not self.rehearsal.is_file():
            if self.args.emulator:
                raise Skip('no rehearsal.elf (--rehearsal FILE): not built in the emulator run')
            raise Failed(f'{self.rehearsal} was not built')
        # it believes it was started from the flash: no POWER, no menus
        self.start(folder, self.rehearsal, self.sd(folder), check=False)
        self.step('wait-log "camera: build" 30', 'wait-log "camera: battery" 20', 'sleep 3', 'shot starter-app.png')
        self.expect_build(APP)
        return 'the starter unpacked the app and it runs; look at starter-app.png'

    def sd(self, folder, *files, settings=None):
        """For the emulator: the options that give it a card. Nothing on the camera."""
        if not self.args.emulator:
            return ''
        folder.mkdir(parents=True, exist_ok=True)
        card = folder / 'card.img'
        extra = [f'APPS/{f.name}={f}' for f in files]
        subprocess.run([sys.executable, str(ROOT / 'emu/tools/mkfat32.py'), str(card), *extra], check=True, capture_output=True)
        return f'--sd {shlex.quote(str(card))}'

    def tour(self, folder):
        emu = self.sd(folder)
        if emu:
            scene = folder / 'busy.pgm'
            subprocess.run([sys.executable, str(ROOT / 'rust-sdk/pd1000/tools/gen_scene.py'), 'busy', str(scene)], check=True, capture_output=True)
            emu += f' --scene {shlex.quote(str(scene))}'
        self.start(folder, APP, emu)
        for where, words in camtest.steps([str(TOUR)]):
            print(f'    {where}: {shlex.join(words)}', flush=True)
            self.test.step(words)

    def run_demo(self, listed):
        """From the menu, Photo chosen: Applications, the demo, POWER held."""
        self.step('key DOWN', 'key DOWN', 'key DOWN', 'key SHUTTER', 'wait-log "camera: page applications"', 'wait-log " applications" 20', 'sleep 1')       # pictures are read: a short press then is not heard
        for _ in range(listed.index('demo.elf')):
            self.step('key DOWN')
        self.step('key SHUTTER')
        self.test.wait(1.5)
        self.test.poll()
        if 'camera: alarm due' in self.test.text[self.test.found:]:      # an alarm within two hours: asked first
            self.step('key SHUTTER')
        self.step('wait-log "VPC-DEMO:" 40', 'sleep 2')      # (the app's last lines are gone with it)
        self.expect_build(DEMO)                             # POWER is held only for this program, which goes back
        self.step('shot demo.png')
        self.test.may_switch_off = True
        try:
            self.step('hold POWER 4')
        except Failed as exc:
            if 'does not answer' not in str(exc) and 'emulator ended' not in str(exc):
                raise
        finally:
            self.test.may_switch_off = False

    def apps_with(self, folder):
        self.start(folder, APP, self.sd(folder, APP, DEMO))
        listed = ['demo.elf'] if self.args.emulator else self.put_programs()
        self.run_demo(listed)
        self.step('wait-log "camera: build" 60', 'sleep 3')
        self.expect_build(APP)
        self.step('shot back.png', 'key SHUTTER', 'wait-log "camera: page applications"', 'shot list.png', 'key BACK', 'wait-log "camera: page menu"')
        return 'back in the camera application with Applications chosen'

    def apps_without(self, folder):
        self.start(folder, APP, self.sd(folder, DEMO))
        aside = [('camera.elf', 'camera.elf.aside'), ('launcher.elf', 'launcher.elf.aside')]
        listed = ['demo.elf'] if self.args.emulator else self.rename(aside)
        self.run_demo(listed)
        if self.args.emulator:
            self.camera.process.wait(timeout=60)
            if 'watchdog control = 0x39' not in (folder / 'emulator.log').read_text(errors='replace'):
                raise Failed('no restart in emulator.log')
            self.camera.log.close()
            (folder / 'camera.log').write_text(self.test.text)
            self.camera = self.test = None
            return 'the camera restarts'
        self.close()
        wait_for_stock()
        unmount_card()
        self.start(folder / 'after', APP)
        self.rename([(new, old) for old, new in aside])
        return 'the camera restarted into the stock firmware; the card is as before'

    def alarm(self, folder):
        if not ALARM.is_file():
            raise Skip('no tests/alarm.py here: Horloge is not in this tree')
        spec = importlib.util.spec_from_file_location('alarm_test', ALARM)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        self.start(folder, APP, self.sd(folder))
        module.run(self.test)
        return 'rang and stopped; whether it was heard, nobody knows'

    def steps(self):
        return [('romread', self.romread, [ROMREAD]), ('starter', self.starter_step, [APP]), ('tour', self.tour, [APP, TOUR]),
                ('apps-with', self.apps_with, [APP, DEMO]), ('apps-without', self.apps_without, [APP, DEMO]), ('alarm', self.alarm, [APP])]


def names(mount):
    """The programs the application lists from this card, in its order."""
    apps = mount / 'APPS'
    all = [p.name for p in apps.iterdir() if p.is_file() and not p.name.startswith('.') and p.name.lower().endswith('.elf')]
    return sorted((n for n in all if n.lower() not in ('camera.elf', 'launcher.elf')), key=str.lower)


def wait_for_stock():
    """The stock firmware's USB device with the card accepted (0219:3280): the camera restarted and is on."""
    import apxd
    end = time.monotonic() + 60
    while time.monotonic() < end:
        if apxd.usb.core.find(idVendor=0x0219, idProduct=0x3280):
            return
        time.sleep(0.5)
    if apxd.usb.core.find(idVendor=0x1908, idProduct=0x3282):
        raise Failed('the stock firmware is a webcam only (1908:3282): it has not accepted the card')
    raise Failed('no stock firmware on the bus after leaving the demo: off, or stuck')


def unmount_card():
    """The stock firmware's disk is the one with our APPS/demo.elf."""
    end = time.monotonic() + 30
    while time.monotonic() < end:
        for volume in Path('/Volumes').iterdir():
            if (volume / 'APPS' / 'demo.elf').is_file():
                subprocess.run(['diskutil', 'unmountDisk', str(volume)], check=True)
                return
        time.sleep(1)
    print('    the card did not show up as a disk here: nothing to unmount')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--who', default='', help='the name of the session, or "owner" (the camera\'s claim)')
    parser.add_argument('--out', type=Path, help='the folder of logs and pictures (camera-return-TIME)')
    parser.add_argument('--dry-run', action='store_true')
    parser.add_argument('--emulator', action='store_true')
    parser.add_argument('--from', dest='first', type=int, default=1, metavar='N')
    parser.add_argument('--starter', type=Path, help='the worktree that has rust-sdk/flashboot')
    parser.add_argument('--rehearsal', type=Path, help='a rehearsal.elf already built')
    args = parser.parse_args()
    args.out = (args.out or Path(f'camera-return-{datetime.datetime.now():%Y%m%d-%H%M%S}')).resolve()
    run = Run(args)
    plan = run.steps()
    missing = [str(f) for _, _, files in plan for f in files if not f.is_file()]
    if missing:
        sys.exit('missing: ' + ', '.join(sorted(set(missing))))
    if args.dry_run:
        for f in (ROMREAD, APP, DEMO):
            print(f'{f.relative_to(ROOT)}: build {build_of(f)}')
        for number, (name, what, _) in enumerate(plan, 1):
            note = '' if name != 'alarm' or ALARM.is_file() else ' (skipped: no tests/alarm.py)'
            print(f'{number}. {name}{note}')
        if not args.rehearsal:
            print('before any USB contact, for step 2:')
            for command, where in run.build_starter():
                print(f'    (cd {where} && {command})')
        print('dry run: nothing built, no USB')
        return
    if not args.emulator:
        if not args.who:
            if os.environ.get('CLAUDECODE'):
                sys.exit('say which session tests: --who "SESSION" (see camclaim.py)')
            args.who = 'owner'
    args.out.mkdir(parents=True, exist_ok=True)
    built = None
    if not args.emulator and not args.rehearsal and args.first <= 2:
        for command, where in run.build_starter():                  # before the camera is touched
            print(f'  {command}', flush=True)
            if subprocess.run(command, shell=True, cwd=where).returncode:
                built = f'the starter did not build ({where})'
                break
    if not args.emulator:
        other = camclaim.take(args.who, 'return_tests.py')
        if other:
            sys.exit(f'the camera is taken by {camclaim.text(other)}\nnothing was done to the camera')
    results, failed = [], False
    try:
        for number, (name, what, _) in enumerate(plan, 1):
            if number < args.first or failed:
                results.append(f'{number}. {name}: not run')
                continue
            print(f'{number}. {name}', flush=True)
            try:
                if name == 'starter' and built:
                    raise Failed(built)
                said = what(args.out / f'{number}-{name}')
                results.append(f'{number}. {name}: PASS{f" ({said})" if said else ""}')
            except Skip as exc:
                results.append(f'{number}. {name}: SKIPPED ({exc})')
            except (Exception, SystemExit, KeyboardInterrupt) as exc:
                failed = True
                results.append(f'{number}. {name}: FAIL ({type(exc).__name__}: {exc})')
            finally:
                run.close()
    finally:
        if not args.emulator:
            subprocess.run([sys.executable, str(ROOT / 'tools/camclaim.py'), 'done', args.who])
        summary = '\n'.join(results)
        (args.out / 'summary.txt').write_text(summary + '\n')
        print(f'\n{summary}\nlogs and pictures: {args.out}')
    if failed:
        print('stopped; the camera is left as it is. A card with .aside files: rename them back.')
        sys.exit(1)


if __name__ == '__main__':
    main()
