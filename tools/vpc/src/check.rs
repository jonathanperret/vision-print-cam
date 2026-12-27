//! What a linked file must be before it becomes a program.
use crate::{Result, elf::Linked, paths, program::Program};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The two changes of the clock's PLL. While one runs the RAM does not answer, so its loop must be in one line of the instruction cache, with the
/// very instructions tried on the camera.
const CRITICAL: [u8; 28] = [
    0x5c, 0x28, 0x20, 0xc2, 0x58, 0x30, 0x20, 0xc2, 0xf4, 0x01, 0x80, 0x9c, 0xff, 0xff, 0x84, 0x9c, 0x00, 0x00, 0x24, 0xbc, 0xfe, 0xff, 0xff, 0x13, 0x00, 0x00, 0x00, 0x15,
];
/// name, the PLL's coefficient and control
const CLOCKS: [(&str, u32, u32); 2] = [("clock_up_critical", 0x112a_8800, 0x1123), ("clock_down_critical", 0x0b71_b000, 0x1623)];

fn clock(linked: &Linked, name: &str, coefficient: u32, control: u32) -> Result {
    let symbol = linked.symbol(name).ok_or_else(|| format!("no {name}: the clock change is missing"))?;
    let section = symbol.section.map(|n| &linked.sections[n]).ok_or_else(|| format!("{name} is in no section"))?;
    let (data, at) = (linked.data(section), (symbol.address - section.address) as usize);
    if symbol.address % 32 != 0 {
        return Err(format!("{name} is at {:#x}, not at the start of a cache line", symbol.address));
    }
    if data.get(at..at + 28) != Some(&CRITICAL) {
        return Err(format!("{name}: other instructions than those tried on the camera"));
    }
    // The three loads of the constants come before it, with nothing but l.nop between.
    let loads: Vec<u8> = [0x18a0_0000 | coefficient >> 16, 0xa8a5_0000 | coefficient & 0xffff, 0x9cc0_0000 | control].iter().flat_map(|w| w.to_le_bytes()).collect();
    let start = (0..=at.saturating_sub(12)).rev().step_by(4).find(|&s| data[s..].starts_with(&loads)).filter(|s| at - s <= 44);
    let start = start.ok_or_else(|| format!("{name}: other constants than those tried on the camera"))?;
    if data[start + 12..at].chunks_exact(4).any(|w| w[3] >> 2 != 5) {
        return Err(format!("{name}: something between the constants and the change"));
    }
    Ok(())
}

pub fn linked(linked: &Linked, whole_program: bool) -> Result {
    if linked.symbol("clock_faster_critical").is_some() {
        clock(linked, "clock_faster_critical", 0x16e3_6000, 0x1123)?;
    }
    for (name, coefficient, control) in CLOCKS {
        if whole_program || linked.symbol(name).is_some() {
            clock(linked, name, coefficient, control)?;
        }
    }
    let named = |what: &str, wanted: &dyn Fn(&crate::elf::Symbol) -> bool| {
        let names: BTreeSet<_> = linked.symbols.iter().filter(|s| wanted(s)).map(|s| s.name.as_str()).collect();
        if names.is_empty() { Ok(()) } else { Err(format!("{what}: {}", names.into_iter().take(12).collect::<Vec<_>>().join(", "))) }
    };
    named("undefined names", &|s| s.undefined && !s.weak && !s.name.is_empty())?;
    // Code that runs from on-chip RAM is not there before `main`: the start-up, which waits and prints, must not need it. The first crate in
    // Rust's name of a function says whose it is; emu/cli/src/bin/code-order.rs chooses by the same rule.
    let early = |name: &str| {
        let Some((_, rest)) = name.strip_prefix("_R").and_then(|n| n.split_once("Cs")).and_then(|(_, n)| n.split_once('_')) else { return true };
        let krate = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        ["core", "alloc", "compiler_builtins", "jt5295"].iter().any(|k| krate.starts_with(k)) || name.contains("6jt5295")
    };
    named("in on-chip RAM (code-inside.ld), but the start-up may call them", &|s| {
        s.size != 0 && s.section.is_some_and(|n| linked.sections[n].name == ".internal") && early(&s.name)
    })?;
    named("names of the C SDK", &|s| s.name.starts_with("apx_"))
}

pub fn files(args: &[String]) -> Result {
    for path in args {
        let file = paths::read(Path::new(path))?;
        match Linked::read(file.clone()) {
            Ok(l) if !l.symbols.is_empty() => linked(&l, l.symbol("__kernel_fixed_end").is_none()),
            _ => Program::parse(&file).map(|_| ()),
        }
        .map_err(|why| format!("{path}: {why}"))?;
        println!("{path}: good");
    }
    Ok(())
}

/// The registers the launcher's kernel may write, and where each was found: the stock firmware's routine, or what starts a program.
const WRITES: [(u32, &str); 74] = [
    (0x8840, "0205c3b8"),
    (0x9280, "0205c3c4"),
    (0x8344, "0205c3d0"),
    (0x8100, "0205c3e8"),
    (0x8080, "0205c3f8"),
    (0x80c0, "0205c3f8"),
    (0x8040, "0205c408 0205c488"),
    (0x8000, "sd: PA2 low"),
    (0x9880, "0205c494"),
    (0x9884, "0205c4cc"),
    (0x9888, "0205c4bc"),
    (0x988c, "0205c628"),
    (0x9890, "0205c7c8"),
    (0x9894, "0205c7e4"),
    (0x9898, "0205c608"),
    (0x989c, "0205c610"),
    (0x88e0, "0202a8dc: the PMIC"),
    (0x88ec, "0202a668, the same"),
    (0x880c, "02027f6c 02027f88: the watchdog"),
    (0x8858, "the clock"),
    (0x885c, "the clock"),
    (0xa004, "USB pull-up"),
    (0x181c, "caches"),
    (0x180c, "caches"),
    (0x1814, "caches"),
    (0x1800, "caches"),
    (0x2000, "caches"),
    (0x2008, "caches"),
    (0x8850, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x8844, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9000, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9004, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9008, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x900c, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9244, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9248, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x924c, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9250, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9254, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9258, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x925c, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9260, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9264, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9268, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x926c, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9270, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9274, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x9278, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x927c, "flash.rs of jt5295, after 02029e74 0202a094 0202a0e8 0202a1f4"),
    (0x8010, "lcd.rs of jt5295, after 02034b0c"),
    (0xa800, "lcd.rs of jt5295, after 02034b0c"),
    (0xa804, "lcd.rs of jt5295, after 02034b0c"),
    (0xa840, "lcd.rs of jt5295, after 02034b0c"),
    (0xa844, "lcd.rs of jt5295, after 02034b0c"),
    (0xa848, "lcd.rs of jt5295, after 02034b0c"),
    (0xa84c, "lcd.rs of jt5295, after 02034b0c"),
    (0xa854, "lcd.rs of jt5295, after 02034b0c"),
    (0xa858, "lcd.rs of jt5295, after 02034b0c"),
    (0xa85c, "lcd.rs of jt5295, after 02034b0c"),
    (0xa868, "lcd.rs of jt5295, after 02034b0c"),
    (0xa86c, "lcd.rs of jt5295, after 02034b0c"),
    (0xc800, "lcd.rs of jt5295, after 02034b0c"),
    (0xc80c, "lcd.rs of jt5295, after 02034b0c"),
    (0xc810, "lcd.rs of jt5295, after 02034b0c"),
    (0xc818, "lcd.rs of jt5295, after 02034b0c"),
    (0xc820, "lcd.rs of jt5295, after 02034b0c"),
    (0xc828, "lcd.rs of jt5295, after 02034b0c"),
    (0xc82c, "lcd.rs of jt5295, after 02034b0c"),
    (0xc830, "lcd.rs of jt5295, after 02034b0c"),
    (0xc834, "lcd.rs of jt5295, after 02034b0c"),
    (0xc920, "lcd.rs of jt5295, after 02034b0c"),
    (0xc924, "lcd.rs of jt5295, after 02034b0c"),
    (0xc928, "lcd.rs of jt5295, after 02034b0c"),
    (0xc92c, "lcd.rs of jt5295, after 02034b0c"),
];
/// Not the kernel's: the RAM's limits and the second 4 KB of the emptying of the data cache (kernel_jump).
const OTHERS: [i64; 6] = [
    0x0200_0000,
    0x0200_1000,
    0x0240_0000,
    // not addresses: how the screen's controller cuts a pixel (screen.rs), and four of deflate's numbers (flash.rs, ORDER)
    0x0210_0000,
    0x0210_0008,
    0x020d_030c,
];
const RAM: std::ops::RangeInclusive<i64> = 0x0200_0000..=0x0240_0000;
/// Free memory once a program has ended, which the kernel uses then: from flash.rs's BUFFER to the end of lib.rs's WORK.
const FREE: std::ops::Range<i64> = 0x0228_0000..0x023a_0000;
/// Its loader's place (kernel.ld), and its end, which is an address in the kernel too.
const LOADER: std::ops::RangeInclusive<i64> = 0x023e_9000..=0x023e_b000;

/// The kernel is linked by itself, so a name it lacks already stopped the link. Here: every address in its code and constants that is in the RAM is
/// its own, apart from the few above, and every register it writes is in the list. `code`: what objdump -d --no-show-raw-insn says.
pub fn kernel(linked: &Linked, code: &str) -> Result {
    let address = |name: &str| linked.symbol(name).map(|s| s.address as i64).ok_or_else(|| format!("the kernel has no {name}"));
    let (start, end) = (address("__kernel_start")?, address("__kernel_end")?);
    address("clock_down_critical")?; // `linked` has looked at it
    let mut problems = Vec::new();
    for s in linked.loaded() {
        let loader = LOADER.contains(&(s.address as i64)) && LOADER.contains(&(s.end() as i64));
        if !loader && ((s.address as i64) < start || s.end() as i64 > end) {
            problems.push(format!("{} is outside {start:#x}..{end:#x}", s.name));
        }
        if !s.empty && s.name != ".text" && s.name != ".loader" {
            for (n, w) in linked.data(s).chunks_exact(4).enumerate() {
                let word = u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as i64;
                if RAM.contains(&word) && !(start..end).contains(&word) && !FREE.contains(&word) && !LOADER.contains(&word) && !OTHERS.contains(&word) {
                    problems.push(format!("{}+{:#x}: address {word:#x}", s.name, 4 * n));
                }
            }
        }
    }
    let number = |text: &str| -> Option<i64> {
        let (sign, text) = text.strip_prefix('-').map_or((1, text), |t| (-1, t));
        text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |t| i64::from_str_radix(t, 16).ok()).map(|n| sign * n)
    };
    let foreign = |value: i64| RAM.contains(&value) && !(start..=end).contains(&value) && !FREE.contains(&value) && !LOADER.contains(&value) && !OTHERS.contains(&value);
    let (mut high, mut written, mut seen) = (BTreeMap::<&str, i64>::new(), BTreeSet::new(), 0);
    for line in code.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let (at, name) = match parts[..] {
            [at, name, ..] if at.ends_with(':') && at.len() > 1 && name.starts_with("l.") => (at.trim_end_matches(':'), name),
            _ => {
                high.clear(); // another function
                continue;
            }
        };
        seen += 1;
        let operands: Vec<&str> = parts.get(2).unwrap_or(&"").split(',').collect();
        let known = |register: &str| high.get(register).copied();
        let memory = operands.iter().find_map(|o| o.strip_suffix(')')?.split_once('('));
        match name {
            "l.j" | "l.jal" | "l.bf" | "l.bnf" => {
                if !i64::from_str_radix(operands[0], 16).is_ok_and(|to| (start..end).contains(&to) || LOADER.contains(&to)) {
                    problems.push(format!("{at}: goes to {}", operands[0]));
                }
            }
            "l.movhi" => {
                let value = operands.get(1).and_then(|o| number(o)).unwrap_or(0) << 16;
                if (0x0200_0000..0x0240_0000).contains(&value) && !(start & !0xffff..end).contains(&value) && !FREE.contains(&value) && !LOADER.contains(&value) && !OTHERS.contains(&value) {
                    problems.push(format!("{at}: address {value:#x}"));
                }
                high.insert(operands[0], value);
                continue;
            }
            "l.ori" | "l.addi" if known(operands[1]).is_some() => {
                let value = known(operands[1]).unwrap_or(0) + operands.get(2).and_then(|o| number(o)).unwrap_or(0);
                if foreign(value) {
                    problems.push(format!("{at}: address {value:#x}"));
                }
            }
            "l.mtspr" => {
                let register = operands.get(2).and_then(|o| number(o)).unwrap_or(-1);
                written.insert(register);
                if operands[0] != "r0" || !WRITES.iter().any(|w| w.0 as i64 == register) {
                    problems.push(format!("{at}: writes register {}, not in the list", operands.join(",")));
                }
            }
            _ => {
                if let Some((offset, base)) = memory
                    && let Some(value) = known(base).zip(number(offset)).map(|(b, o)| b + o)
                    && foreign(value)
                {
                    problems.push(format!("{at}: address {value:#x}"));
                }
            }
        }
        if !matches!(name, "l.sw" | "l.sb" | "l.sh") && !name.starts_with("l.sf") {
            high.remove(operands[0]); // something else is in it now
        }
    }
    if seen == 0 {
        problems.push("no code".into());
    }
    if !problems.is_empty() {
        return Err(format!("the launcher's kernel:\n  {}", problems.join("\n  ")));
    }
    println!("kernel: {start:#x}..{end:#x}, {} registers written", written.len());
    for (register, from) in WRITES.iter().filter(|w| !written.contains(&(w.0 as i64))) {
        println!("  {register:#x} ({from}) is in the list but not written");
    }
    Ok(())
}
