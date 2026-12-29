# Vision Print Camera 211646: firmware work

A kids' camera with a built-in thermal printer, sold by Action as "Vision instant camera en printer"
(article 3222538; label: "Print Camera, Model No. 211646", Vision Products, Apeldoorn). We run our own
code on it, loaded into RAM over USB.

**How to keep this file.** It is read at the start of every session, by sessions that only use the reference, the emulator or the library too:
it holds only the rules that bind everyone and the way to the file for each task. What one kind of work needs goes in that task's file in `docs/agents/`, hardware facts in the reference.
Those files and the READMEs say how things are now, each fact with how it was established: no dates, build numbers (but those of what is installed in a flash) or stories, and no mention of the former C SDK (owner),
but for credits and licences: code or facts taken from someone else's work name the author and link it, where they are used.
Those go in [docs/history](docs/history/README.md), in the file named after the folder (analysis of the hardware and the stock firmware: in `re/`).

## Rules for everyone

- **Nothing is written to the camera's flash without the owner's explicit go-ahead**, each time.
- **Never put a file named `DestBin.bin` in a card's root folder**: the stock firmware would erase the whole flash at power-on and
  program the file in its place, with no check (`re/stock-updater.md`).
- **Nothing touches the real camera**, its card's disk included, before you have read [docs/agents/camera.md](docs/agents/camera.md): one session at a time has it,
  and a wrong pin can energise the print head or the motor.
- **A push publishes** (public repository, and the web page is rebuilt from main). Push without asking (owner) unless
  something is in doubt, such as third-party content, a licence or personal data; then ask first. Before committing, check that
  nothing from `dumps/` is staged but the flash image, the BootROM (`bootrom.bin`, `bootrom-hidden.bin`) and the README.
- **A new worktree goes inside the project's folder, in `.claude/worktrees/NAME`** (owner; Git ignores it), never beside the project nor in a temporary
  folder. From the main folder: `git worktree add -b BRANCH .claude/worktrees/NAME main`. Remove it once its work is merged.
- Do not delete the owner's forks `gcc`, `binutils-gdb`, `picolibc`, `rustc_codegen_gcc` or their `vpc-*` tags: the published Rust
  toolchain release points to them for its sources (GPL).
- **Lines you write or change are at most 100 columns** (owner): code, comments and Markdown
  prose, in every language. Exempt: Markdown tables, links, and data tables in code. For Rust
  code `rustfmt.toml` says the same; comments are wrapped by hand. Older lines are longer: do not
  copy their width, and do not reformat a file you are not otherwise changing.

## What are you here to do?

Read only what your task needs. The first three need nothing more of this repository's rules than the above.

| Task | Read |
|---|---|
| Write code for the hardware, from its description | The hardware reference, [docs/hardware](docs/hardware/README.md): chip, registers, board, pins, each fact with how it is known. `soc/programs.md` there builds and loads a first program |
| Run a program without a camera | The emulator: [emu/README.md](emu/README.md). `vpcemu FILE.elf`; `images/demo.elf` is ready built |
| Write a program in Rust with our library | [tools/vpc/README.md](tools/vpc/README.md) (`cargo vpc` builds, checks and launches); start from one of [rust-sdk/examples](rust-sdk/examples/README.md); the library is `rust-sdk/apx` |
| Launch, test or install on the real camera | [docs/agents/camera.md](docs/agents/camera.md) |
| Change the SDK, a program of ours, the emulator or the tools | [docs/agents/code.md](docs/agents/code.md) |
| Analyse the hardware or the stock firmware; change the reference or the emulator's model | [docs/agents/research.md](docs/agents/research.md) |

What was tried, measured and decided is in [docs/history](docs/history/README.md), by folder (`AGENTS-2026-12-26.md` and `HISTORY.md` there are longer, older versions of this file). Not instructions.
