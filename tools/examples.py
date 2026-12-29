#!/usr/bin/env python3
"""Checks the assembler examples of the hardware reference (docs/hardware): every one is assembled, and those their page says
were run are run in the emulator and compared with a result kept here.

    python3 tools/examples.py             all of it; exit status 1 if anything is wrong
    python3 tools/examples.py NAME...     only these tests of tools/examples/tests.py (no check that every example is covered)
    python3 tools/examples.py --list      every block of the pages, and what it is taken for
    -v                                    each test's output as it runs;  --keep DIR: build there and leave the files

It needs Python 3.11 with Pillow, the GNU binutils the reference builds with (or1k-elf-as, -ld, -objcopy: `apt-get install binutils-or1k-elf`;
where they are not installed, as on macOS, Docker must run: they are used from an image made once from tools/examples/binutils) and
the emulator built (`cargo build --release -p vpcemu` in emu/; EMU=path names another).

What a block is. Every fenced block of a page of docs/hardware that names no language (a line of three backquotes alone) must have an entry
in tools/examples/blocks.toml, under "PAGE#Heading" ("...#2" for the second such block under a heading). The entry says what it is:

    kind = "program"     a whole source: built by the commands of the block named by `commands`, which are read from the page
    kind = "startup"     the start-up of the examples (soc/programs.md), which every fragment is put behind
    kind = "fragment"    an example: it stands for the place the start-up marks. Built as that page says: or1k-elf-ld -Ttext=0x02000000
    kind = "template"    assembler that is not meant to assemble as written: `omit` is the line taken out before it is assembled. Listed
    kind = "commands"    the commands that build a program; they are run for the program that names them
    kind = "text"        anything else: a list of register writes, a drawing, bytes. It may hold no instruction

    status = "run"       the text behind the block must say "run in an emulator", and a test must run the block and pass
    camera = true        the text must also say "run on the camera": a test of
                         tools/examples/camera.py passed there (tools/examples_camera.py, by hand: this check looks at the
                         words only). Without it the text may not say so
    status = "assembled" the text must say "assembled, not run" and not that it was run; `with` lists what the block is assembled with
    status = "shown"     a few lines in the running text, with no status line: assembled like the last, and the text may say neither

A block that is in no entry, an entry with no block, a block marked run that no test ran: each fails the check. Blocks with a language
(```c) are not assembler and are not looked at.

The tests are the functions of tools/examples/tests.py, each given a Test (below): it builds a source from blocks and lines of its own,
runs it and compares.
"""
import atexit
import functools
import hashlib
import importlib.util
import os
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib
import traceback
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PAGES = ROOT / 'docs/hardware'
HERE = ROOT / 'tools/examples'
INCLUDES = PAGES / 'soc'                      # jt5295.inc
STARTUP = 'soc/programs.md#The start-up of the examples'
OUT_AT = 0x02300000                           # where the tests' macro `out` stores words
INSTRUCTION = re.compile(r'^\s*(\w+:)?\s*(l\.[a-z]+\s+r\d|(wr|setb|clrb|field|wait|li|la)\s+\w+,)')      # also the start-up's macros
KINDS = ('program', 'startup', 'fragment', 'template', 'commands', 'text')
ASSEMBLER = ('program', 'startup', 'fragment', 'template')
RUN = re.compile(r'\brun in an emulator', re.I)
NOT_RUN = re.compile(r'\bassembled, not run', re.I)
ON_CAMERA = re.compile(r'\*\*run on the camera\*\*', re.I)

# What the tests add to the start-up: `out N, reg` keeps a word for the comparison; `done` writes the data cache back over those words,
# stops the watchdog and stays there.
HARNESS = f'''
    .macro out n, reg
    l.movhi r31, {OUT_AT >> 16:#x}
    l.sw    4*\\n(r31), \\reg
    .endm
    .macro done
    wr      DCACHE_LEN, 15
    wr      DCACHE_WBADR, {OUT_AT:#x}
    wr      WDT_CON, WDT_CON_STOP
    l.j     .
    .endm
'''


class Failure(Exception):
    pass


class Block:
    def __init__(self, page, heading, n, lines, line, after):
        self.page, self.heading, self.n, self.lines, self.line, self.after = page, heading, n, lines, line, after
        self.key = f'{page}#{heading}' + (f'#{n}' if n > 1 else '')
        self.entry = None
        self.assembled = self.ran = False

    @property
    def text(self):
        return '\n'.join(self.lines) + '\n'

    @property
    def where(self):
        return f'docs/hardware/{self.page}:{self.line}'

    def has_instructions(self):
        return any(INSTRUCTION.match(l) for l in self.lines)


def read_blocks():
    """Every fenced block with no language, of every page: {key: Block}."""
    blocks = {}
    for path in sorted(PAGES.rglob('*.md')):
        page = path.relative_to(PAGES).as_posix()
        lines = path.read_text().split('\n')
        heading, count, start, wanted, last = '', {}, None, False, None
        for i, l in enumerate(lines):
            if l.startswith('```'):
                if start is None:
                    start, wanted = i, l.strip() == '```'
                else:
                    if wanted:
                        count[heading] = count.get(heading, 0) + 1
                        last = Block(page, heading, count[heading], lines[start + 1:i], start + 1, [])
                        blocks[last.key] = last
                    else:
                        last = None
                    start = None
            elif start is None:
                if re.match(r'#+ ', l):
                    heading, last = l.lstrip('#').strip(), None
                elif last is not None:
                    last.after.append(l)          # the text behind a block, up to the next block or heading: its status line
    return blocks


def load_entries(blocks):
    """Reads blocks.toml onto the blocks; returns the problems found."""
    problems = []
    entries = tomllib.loads((HERE / 'blocks.toml').read_text())
    for key, e in entries.items():
        if key not in blocks:
            problems.append(f'tools/examples/blocks.toml: "{key}": the pages have no such block')
            continue
        if e.get('kind') not in KINDS:
            problems.append(f'tools/examples/blocks.toml: "{key}": kind must be one of {", ".join(KINDS)}')
            continue
        blocks[key].entry = e
    for b in blocks.values():
        e = b.entry
        if e is None:
            what = 'an assembler block' if b.has_instructions() else 'a block'
            problems.append(f'{b.where}: {what} that tools/examples/blocks.toml does not have: add "{b.key}"')
            continue
        kind, status, after = e['kind'], e.get('status'), ' '.join(b.after)
        if e.get('commands') in blocks:           # a program's status line stands behind its commands
            after += ' ' + ' '.join(blocks[e['commands']].after)
        elif kind == 'program':
            problems.append(f'tools/examples/blocks.toml: "{b.key}": a program names in `commands` the block of the commands that build it')
            continue
        if kind in ('text', 'commands'):
            if b.has_instructions():
                problems.append(f'{b.where}: "{b.key}" is marked {kind} and holds instructions')
            continue
        if kind == 'template':
            if 'omit' not in e or not any(l.strip() == e['omit'] for l in b.lines):
                problems.append(f'{b.where}: "{b.key}": a template names in `omit` the line that keeps it from assembling')
            continue
        if kind == 'startup':
            continue
        if bool(ON_CAMERA.search(after)) != e.get('camera', False):
            problems.append(f'{b.where}: "{b.key}": the text says "**Run on the camera**" and '
                            'its entry has no camera = true, or the other way round')
        if status == 'run':
            if not RUN.search(after):
                problems.append(f'{b.where}: "{b.key}" is marked run, and the text behind it does not say "run in an emulator"')
        elif status == 'assembled':
            if not NOT_RUN.search(after) or RUN.search(after):
                problems.append(f'{b.where}: "{b.key}" is marked assembled: the text behind it must say "assembled, not run", '
                                'and not "run in an emulator"')
        elif status == 'shown':
            if RUN.search(after) or NOT_RUN.search(after):
                problems.append(f'{b.where}: "{b.key}" is marked shown, and the text behind it has a status line: mark it run or assembled')
        else:
            problems.append(f'tools/examples/blocks.toml: "{b.key}": status must be "run", "assembled" or "shown"')
    return problems


TOP = None                                    # the folder all is built in, which the container sees


@functools.cache
def container():
    """Starts the container with the binutils (tools/examples/binutils), one for the whole run; returns its number. The image is made the first time."""
    def docker(*args, **more):
        return subprocess.run(['docker', *args], stdout=subprocess.PIPE, text=True, **more)
    missing = 'or1k-elf-as not found: apt-get update && apt-get install -y binutils-or1k-elf; or, where there is no such package, start Docker'
    if not shutil.which('docker') or docker('info', stderr=subprocess.DEVNULL).returncode:
        sys.exit(missing)
    recipe = HERE / 'binutils'
    image = 'vpc-or1k-binutils:' + hashlib.sha256((recipe / 'Dockerfile').read_bytes()).hexdigest()[:12]
    if docker('image', 'inspect', image, stderr=subprocess.DEVNULL).returncode:
        print(f'making the Docker image {image}, once', file=sys.stderr)
        if docker('build', '-q', '-t', image, str(recipe)).returncode:
            sys.exit('the Docker image with the binutils could not be made')
    # it ends by itself after an hour, if this script is killed
    r = docker('run', '-d', '--rm', '--init', '--network', 'none', '-u', f'{os.getuid()}:{os.getgid()}', '-v', f'{TOP}:{TOP}', '-v', f'{INCLUDES}:{INCLUDES}:ro',
               image, 'sleep', '3600')
    if r.returncode:
        sys.exit('the container with the binutils did not start')
    number = r.stdout.strip()
    atexit.register(docker, 'kill', number, stderr=subprocess.DEVNULL)
    return number


def tool(name, cwd):
    """The command that runs one of the binutils the reference names, in the folder `cwd`: the computer's own, else those of the container."""
    path = shutil.which(name)
    return [path] if path else ['docker', 'exec', '-w', str(cwd), container(), name]


def emulator():
    path = os.environ.get('EMU') or ROOT / 'emu/target/release/vpcemu'
    if not Path(path).exists():
        sys.exit(f'{path} not found: cargo build --release -p vpcemu, in emu/')
    return str(path)


def sh(cmd, cwd):
    r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if r.returncode or r.stderr.strip():          # a warning of the assembler fails too
        raise Failure(f'{" ".join(shlex.quote(str(c)) for c in cmd)}\n{r.stdout}{r.stderr}'.strip())
    return r.stdout


class Result:
    """A run: `uart` the text sent, `log` the emulator's own lines (without their time and pc), `words` what `out` stored, `files`."""

    def __init__(self, stderr, folder):
        self.stderr, self.folder = stderr, folder
        self.uart_lines = re.findall(r'^\[uart +([\d.]+)s\] ?(.*)$', stderr, re.M)
        self.uart = '\n'.join(t for _, t in self.uart_lines)
        self.log = re.findall(r'^\[emu +[\d.]+s(?: pc=[0-9a-f]+)?\] (.*)$', stderr, re.M)
        self.words = []
        m = re.search(r'^vpcemu: ([\d.]+) emulated seconds.*pc=([0-9a-f]+)', stderr, re.M)
        self.seconds, self.pc = (float(m.group(1)), int(m.group(2), 16)) if m else (None, None)

    def file(self, name):
        return (self.folder / name).read_bytes()

    def logged(self, pattern):
        return [l for l in self.log if re.search(pattern, l)]

    def time_of(self, pattern):
        """The emulated time of the first line of the emulator that matches, or None."""
        m = re.search(r'^\[emu +([\d.]+)s[^\]]*\] .*(?:' + pattern + ')', self.stderr, re.M)
        return float(m.group(1)) if m else None


class Test:
    def __init__(self, name, blocks, folder, verbose):
        self.name, self.blocks, self.folder, self.verbose, self.ROOT = name, blocks, folder, verbose, ROOT
        self.fetched, self.built, self.ran, self.failures, self.runs = [], [], [], [], 0
        folder.mkdir(parents=True, exist_ok=True)

    # --- sources -------------------------------------------------------------------------------------------------------------
    def block(self, key, build=True):
        """The text of an assembler block. `build=False`: only to read it; else it counts as assembled once a build with it succeeds."""
        if key not in self.blocks:
            raise Failure(f'no block "{key}" in the pages')
        b = self.blocks[key]
        if b.entry is None or b.entry['kind'] not in ASSEMBLER:
            raise Failure(f'"{key}" is not marked as assembler in blocks.toml')
        if build:
            self.fetched.append(b)
        lines = b.lines
        if b.entry['kind'] == 'template':
            lines = [l for l in lines if l.strip() != b.entry['omit']]
        return '\n'.join(lines) + '\n'

    def text(self, key):
        """The lines of a block that is not assembler (a table of a page)."""
        if key not in self.blocks:
            raise Failure(f'no block "{key}" in the pages')
        return self.blocks[key].lines

    def part(self, p):
        """A part of a source: a block's key ("page.md#Heading"), or assembler lines of the test's own."""
        return self.block(p) if re.match(r'[\w/.-]+\.md#', p) else p.rstrip('\n') + '\n'

    def macros(self):
        """The start-up's macros alone: its lines before `.section .text`. For a test that starts in another way."""
        text = self.block(STARTUP)
        head, sep, _ = text.partition('    .section .text\n')
        if not sep:
            raise Failure('the start-up of the examples has no line ".section .text" any more')
        return head + HARNESS

    def fragment(self, parts, end='    done\n'):
        """The start-up of the examples, the parts at the place it marks, and an end."""
        start = self.block(STARTUP)
        if not start.rstrip().endswith('# an example goes here'):
            raise Failure('the start-up of the examples no longer ends with its mark, "# an example goes here"')
        return start + HARNESS + ''.join(self.part(p) for p in parts) + end

    # --- building ------------------------------------------------------------------------------------------------------------
    def assemble(self, source, name='p', at=0x02000000):
        """Assembles and links as soc/programs.md does for a fragment; returns --ram arguments for the emulator (NAME-code.bin)."""
        (self.folder / f'{name}.S').write_text(source)
        return self.build([f'or1k-elf-as -I . -o {name}.o {name}.S',
                           f'or1k-elf-ld -Ttext={at:#x} -o {name}.elf {name}.o',
                           f'or1k-elf-objcopy -O binary -j .text --reverse-bytes=4 {name}.elf {name}-code.bin   # to {at:#x}'])

    def build(self, commands, sizes=True):
        """Runs build commands as a page gives them (or1k-elf-as, -ld, -objcopy only). Each objcopy line ends with a comment
        "[N bytes, ]to ADDRESS": the size is compared, and the pieces come back as --ram arguments."""
        ram = []
        for line in commands:
            command, _, comment = line.partition('#')
            words = shlex.split(command)
            if not words:
                continue
            if words[0] not in ('or1k-elf-as', 'or1k-elf-ld', 'or1k-elf-objcopy'):
                raise Failure(f'a build command that is not the assembler, the linker or objcopy: {line}')
            if words[0] == 'or1k-elf-as':
                words = [w if w != '.' else str(INCLUDES) for w in words]      # -I .: the folder jt5295.inc is in
            sh(tool(words[0], self.folder) + words[1:], self.folder)
            if words[0] == 'or1k-elf-objcopy':
                m = re.search(r'(?:(\d+) bytes, )?to `?(0x[0-9a-f]+)', comment)
                if not m:
                    raise Failure(f'no "to ADDRESS" in the comment of: {line}')
                size = (self.folder / words[-1]).stat().st_size
                if sizes and m.group(1) and int(m.group(1)) != size:
                    raise Failure(f'{words[-1]} has {size} bytes, and the page says {m.group(1)}: {line.strip()}')
                if size:
                    ram += ['--ram', f'{int(m.group(2), 16):x}:{words[-1]}']
        self.built += self.fetched
        self.fetched = []
        return ram

    def program(self, key, edit=None):
        """Builds a whole program with the commands its entry names; `edit` changes the source first. Returns --ram arguments."""
        source = self.block(key)
        commands = self.blocks[self.blocks[key].entry['commands']].lines
        name = next(w for w in shlex.split(commands[0]) if w.endswith('.S'))
        (self.folder / name).write_text(edit(source) if edit else source)
        return self.build(commands, sizes=edit is None)          # the sizes the page gives are those of the source as it stands

    def symbol(self, name, elf='p.elf'):
        for line in sh(tool('or1k-elf-nm', self.folder) + [elf], self.folder).splitlines():
            f = line.split()
            if len(f) == 3 and f[2] == name:
                return int(f[0], 16)
        raise Failure(f'no symbol {name} in {elf}')

    # --- running -------------------------------------------------------------------------------------------------------------
    def emu(self, args, seconds=0.5, out=True):
        """Runs the emulator with these arguments, the caches holding their contents; returns a Result. `out`: with the words of `out`."""
        cmd = [emulator(), '--root', str(ROOT), '--cache-contents', '--seconds', str(seconds)] + [str(a) for a in args]
        if out:
            (self.folder / 'out.bin').unlink(missing_ok=True)
            cmd += ['--dump', f'{OUT_AT:x}:40:out.bin']
        r = subprocess.run(cmd, cwd=self.folder, capture_output=True, text=True, timeout=600)
        self.runs += 1
        (self.folder / f'run{self.runs}.txt').write_text(' '.join(cmd) + '\n' + r.stderr + r.stdout)
        if self.verbose:
            print(r.stderr, end='')
        if r.returncode:
            raise Failure(f'vpcemu ended with {r.returncode}:\n' + '\n'.join(r.stderr.splitlines()[-8:]))
        self.ran += [b for b in self.built if b not in self.ran]
        result = Result(r.stderr, self.folder)
        if out:
            result.words = list(struct.unpack('<16I', result.file('out.bin')))
        return result

    def run(self, parts, args=(), seconds=0.5, end='    done\n'):
        """The usual test: the parts behind the start-up, started as the USB loader starts a program."""
        ram = self.assemble(self.fragment(parts, end))
        return self.emu(ram + ['--entry', '2000000'] + list(args), seconds)

    def write(self, name, data):
        (self.folder / name).write_bytes(data)
        return name

    # --- comparing -----------------------------------------------------------------------------------------------------------
    def check(self, ok, what):
        if not ok:
            self.failures.append(what)

    def eq(self, got, want, what):
        def show(v):
            return f'{v:#x}' if isinstance(v, int) else (v.hex() if isinstance(v, bytes) and len(v) <= 32 else
                                                         f'{len(v)} bytes, sha256 {hashlib.sha256(v).hexdigest()[:16]}'
                                                         if isinstance(v, bytes) else repr(v))
        self.check(got == want, f'{what}: {show(got)}, expected {show(want)}')

    def near(self, got, want, by, what):
        self.check(got is not None and abs(got - want) <= by, f'{what}: {got}, expected {want} +- {by}')

    def quiet(self, result, but=()):
        """The log has no complaint: no line of the emulator's but those that only tell how it was started, and `but` (patterns)."""
        for l in result.log:
            if not any(re.search(p, l) for p in tuple(but) + QUIET):
                self.failures.append(f'the emulator said: {l}')
                break


# Lines of the emulator that are no complaint: what it was given and how it starts.
QUIET = (r'^PLL1: CPU clock \d+ Hz$',)


def main():
    args = sys.argv[1:]
    verbose = '-v' in args
    keep = None
    if '--keep' in args:
        keep = Path(args[args.index('--keep') + 1]).resolve()
        del args[args.index('--keep'):args.index('--keep') + 2]
    names = [a for a in args if not a.startswith('-')]
    blocks = read_blocks()
    problems = load_entries(blocks)
    if '--list' in args:
        for b in blocks.values():
            e = b.entry or {}
            print(f'{e.get("kind", "?"):9} {e.get("status", ""):9} {b.key}  ({len(b.lines)} lines)')
        for p in problems:
            print('PROBLEM', p)
        return 1 if problems else 0

    spec = importlib.util.spec_from_file_location('examples_tests', HERE / 'tests.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    tests = {n[5:].replace('_', '-'): f for n, f in vars(module).items() if n.startswith('test_') and callable(f)}
    for n in names:
        if n not in tests:
            sys.exit(f'no test {n}; there are: {" ".join(tests)}')

    global TOP
    top = TOP = keep or Path(tempfile.mkdtemp(prefix='examples-')).resolve()
    top.mkdir(parents=True, exist_ok=True)
    failed = []
    try:
        for name, f in tests.items():
            if names and name not in names:
                continue
            t = Test(name, blocks, top / name, verbose)
            try:
                f(t)
            except Failure as e:
                t.failures.append(str(e))
            except Exception:
                t.failures.append(traceback.format_exc())
            for b in t.built:                   # what was assembled was assembled, even if the comparison failed later
                b.assembled = True
            if t.failures:
                failed.append(name)
                print(f'FAIL  {name}')
                for x in t.failures:
                    print('      ' + x.replace('\n', '\n      '))
            else:
                for b in t.ran:
                    b.ran = True
                if verbose or names:
                    print(f'ok    {name}')
        # The blocks marked assembled, with what their entry names
        if not names:
            for b in blocks.values():
                e = b.entry
                if e and e['kind'] in ASSEMBLER and not b.assembled and (e.get('status') in ('assembled', 'shown') or e['kind'] == 'template'):
                    t = Test('assemble', blocks, top / ('assemble-' + re.sub(r'\W+', '-', b.key)), verbose)
                    try:
                        if e['kind'] == 'fragment':
                            t.assemble(t.fragment(e.get('with', []) + [b.key]))
                        elif 'commands' in e:
                            t.program(b.key)
                        else:
                            raise Failure('blocks.toml does not say how to build it (`commands`)')
                        b.assembled = True
                    except Failure as x:
                        problems.append(f'{b.where}: "{b.key}" does not assemble:\n{x}')
    finally:
        if not keep and not failed and not problems:
            shutil.rmtree(top, ignore_errors=True)
        elif not keep:
            print(f'the sources, the files built and each run\'s output are left in {top}')

    asm = [b for b in blocks.values() if b.entry and b.entry['kind'] in ASSEMBLER]
    if not names:
        for b in asm:
            if not b.assembled:
                problems.append(f'{b.where}: "{b.key}" was not assembled by any test')
            elif b.entry.get('status') == 'run' and not b.ran:
                problems.append(f'{b.where}: "{b.key}" is marked run, and no test that passed ran it')
    for p in problems if not names else []:
        print('PROBLEM ' + p)
    templates = [b for b in asm if b.entry['kind'] == 'template']
    for b in templates:
        print(f'not assemblable as written: {b.key} (assembled without its line "{b.entry["omit"]}")')
    marked_run = [b for b in asm if b.entry.get('status') == 'run']
    print(f'{len(blocks)} blocks: {len(asm)} of assembler, {len(blocks) - len(asm)} of text or commands. '
          f'{sum(b.assembled for b in asm)} assembled, {len(templates)} of them marked not assemblable as written; '
          f'{sum(b.ran for b in marked_run)} run of the {len(marked_run)} their pages say were run. '
          f'{len(tests) if not names else len(names)} tests, {len(failed)} failed.')
    return 1 if problems or failed else 0


if __name__ == '__main__':
    sys.exit(main())
