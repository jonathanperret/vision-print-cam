//! Finds an order of a program's functions with few code cache misses, for `ld --section-ordering-file`.
//!
//!   code-order --map PROGRAM.map [--seconds 40] [--part FROM:COUNT] [--inside ADDRESS:BYTES] [--out FILE.ld] TRACE...
//!
//! The traces are `vpcemu --code-trace`'s, of the very build the map describes; its functions must start on cache lines
//! (`-falign-functions=16`), so that a function moved is still the same lines. The cache is the camera's as the emulator has it:
//! 8 KB, 16-byte lines, 2 ways, the last used kept. `--inside`: that much code can go to on-chip RAM (`code-inside.ld`, beside FILE.ld). Without `--out` it only says how many misses there are, and where.
use std::collections::HashMap;
use std::fs;

/// What the linker moves as a whole: an input section, with what follows it up to the next one that starts on a line.
struct Chunk {
    pattern: String,
    name: String,
    start: u32, // in lines
    lines: u32,
}

/// The input sections of `.text`, from the linker's map.
fn chunks(map: &str) -> Vec<Chunk> {
    let text = map.split("Linker script and memory map").nth(1).expect("not a linker map");
    let mut found: Vec<(u32, u32, String, String)> = Vec::new();
    let mut section: Option<String> = None;
    for l in text.lines() {
        if l.starts_with(".rodata") {
            break;
        }
        let mut words: Vec<&str> = l.split_whitespace().collect();
        if l.starts_with(" .text") {
            section = Some(words.remove(0).to_string());
        } else if !l.starts_with("                0x") {
            section = None;
        }
        if words.len() >= 3 && words[1].starts_with("0x") {
            if let Some(s) = section.take() {
                let hex = |w: &str| u32::from_str_radix(&w[w.len().saturating_sub(8).max(2)..], 16).unwrap_or(0);
                if hex(words[1]) > 0 && hex(words[0]) >= 0x0200_0000 {
                    found.push((hex(words[0]), hex(words[1]), s, words[2..].join(" ")));
                }
            }
        }
    }
    found.sort();
    let mut out: Vec<Chunk> = Vec::new();
    for (at, size, section, file) in found {
        let end = (at + size).div_ceil(16);
        if at % 16 != 0 {
            if let Some(last) = out.last_mut() {
                last.lines = end - last.start;
                last.name += "+";
            }
            continue;
        }
        let pattern = if section == ".text" {
            // no name to go by: the file, in its archive if it has one
            let base = file.rsplit('/').next().unwrap_or(&file);
            match base.split_once('(') {
                Some((lib, member)) => format!("*{}:{}(.text)", lib, member.trim_end_matches(')')),
                None => format!("*{}(.text)", base),
            }
        } else {
            format!("*({})", any_crate_hash(&section))
        };
        out.push(Chunk { pattern, name: if section == ".text" { file.rsplit('/').next().unwrap_or("").to_string() } else { section[6..].to_string() }, start: at / 16, lines: end - at / 16 });
    }
    out
}

/// Rust's names have a hash per crate, `Cs22TGiqlwIZs_`: any will do.
fn any_crate_hash(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), String::new(), 0);
    while i < b.len() {
        if b[i..].starts_with(b"Cs") {
            let n = b[i + 2..].iter().take_while(|c| c.is_ascii_alphanumeric()).count();
            if n >= 8 && b.get(i + 2 + n) == Some(&b'_') {
                out += "Cs*_";
                i += n + 3;
                continue;
            }
        }
        out.push(b[i] as char);
        i += 1;
    }
    out
}

/// Whether nothing calls a function before the program's `main` has put it in on-chip RAM: the drivers' (jt5295) and the standard library's
/// run in the start-up, which waits and prints. The first crate in Rust's name of it says whose it is. `vpc` checks the same when it links.
fn can_go_inside(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("_R").and_then(|n| n.split_once("Cs")).and_then(|(_, n)| n.split_once('_')) else { return false };
    let krate = rest.1.trim_start_matches(|c: char| c.is_ascii_digit());
    !["core", "alloc", "compiler_builtins", "jt5295"].iter().any(|k| krate.starts_with(k)) && !name.contains("6jt5295")
}

/// The place of a line in on-chip RAM, where the cache is not used.
const INSIDE: u32 = u32::MAX - 1;

/// The misses of the traces when line `l` of the traced build is at `place[l]`.
fn misses(traces: &[Vec<u32>], place: &[u32], mut each: impl FnMut(u32, u32)) -> u64 {
    let mut n = 0;
    for t in traces {
        let mut sets = [[u32::MAX; 2]; 256];
        for &l in t {
            let p = place[l as usize];
            if p == INSIDE {
                continue;
            }
            let set = &mut sets[(p & 255) as usize];
            if set[0] == p {
                continue;
            }
            let other = set[1];
            set[1] = set[0];
            set[0] = p;
            if other != p {
                n += 1;
                each(l, other);
            }
        }
    }
    n
}

fn lay(order: &[usize], chunks: &[Chunk], first: u32, place: &mut [u32]) {
    let base = chunks[0].start;
    let mut at = first;
    for &c in order {
        let c = &chunks[c];
        for k in 0..c.lines {
            place[(c.start - base + k) as usize] = at + k;
        }
        at += c.lines;
    }
}

fn main() {
    let (mut map, mut out, mut seconds, mut part, mut files) = (None, None, 40u64, (0usize, usize::MAX), Vec::new());
    let (mut inside, mut inside_at) = (0u32, 0u32); // lines, address
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().expect("a value is missing");
        match a.as_str() {
            "--map" => map = Some(value()),
            "--out" => out = Some(value()),
            "--inside" => {
                let v = value();
                let (at, n) = v.split_once(':').expect("--inside ADDRESS:BYTES");
                inside_at = u32::from_str_radix(at.trim_start_matches("0x"), 16).expect("ADDRESS, hex");
                inside = n.parse::<u32>().expect("BYTES") / 16;
            }
            "--seconds" => seconds = value().parse().expect("--seconds N"),
            "--part" => {
                let v = value();
                let (f, n) = v.split_once(':').expect("--part FROM:COUNT");
                part = (f.parse().expect("FROM"), n.parse().expect("COUNT"));
            }
            _ => files.push(a),
        }
    }
    let chunks = chunks(&fs::read_to_string(map.expect("--map FILE")).expect("the map"));
    let base = chunks[0].start;
    let total = chunks.last().map(|c| c.start + c.lines - base).expect("no code in the map");
    let traces: Vec<Vec<u32>> = files.iter().map(|f| {
        let b = fs::read(f).expect("a trace");
        b.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) / 16).skip(part.0).take(part.1)
            .filter(|&l| l >= base && l < base + total).map(|l| l - base).collect()
    }).collect();
    let mut owner = vec![0usize; total as usize];
    for (i, c) in chunks.iter().enumerate() {
        for k in 0..c.lines {
            owner[(c.start - base + k) as usize] = i;
        }
    }
    let as_built: Vec<u32> = (0..total).map(|l| l + base).collect();
    let mut by = vec![0u64; chunks.len()];
    let accesses: usize = traces.iter().map(Vec::len).sum();
    let start = misses(&traces, &as_built, |l, _| by[owner[l as usize]] += 1);
    println!("{} sections, {} KB; {} line fetches, {} misses ({:.1} %)", chunks.len(), total / 64, accesses, start, start as f64 * 100.0 / accesses as f64);
    // the same cache without fixed places (512 lines, the last used kept): what no order can win back, or nearly
    let mut full = 0u64;
    for t in &traces {
        let (mut last, mut queue, mut held) = (vec![0u64; total as usize], std::collections::VecDeque::new(), 0);
        for (now, &l) in t.iter().enumerate() {
            let now = now as u64 + 1;
            if last[l as usize] == 0 {
                full += 1;
                held += 1;
                last[l as usize] = now;
                queue.push_back((l, now));
                while held > 512 {
                    let (o, at) = queue.pop_front().unwrap();
                    if last[o as usize] == at {
                        last[o as usize] = 0;
                        held -= 1;
                    }
                }
            } else if last[l as usize] + 16 < now {
                last[l as usize] = now;
                queue.push_back((l, now));
            }
        }
    }
    println!("any line anywhere in the cache: {} misses", full);
    let mut worst: Vec<usize> = (0..chunks.len()).collect();
    worst.sort_by_key(|&c| std::cmp::Reverse(by[c]));
    for &c in worst.iter().take(12) {
        println!("  {:5.1} %  {:5} bytes  {}", by[c] as f64 * 100.0 / start as f64, chunks[c].lines * 16, chunks[c].name);
    }
    let Some(out) = out else { return };

    // The functions that are fetched from go first, in the order looked for; all others keep theirs, behind them.
    let mut fetched = vec![0u64; chunks.len()];
    traces.iter().flatten().for_each(|&l| fetched[owner[l as usize]] += 1);
    let hot: Vec<usize> = (1..chunks.len()).filter(|&c| fetched[c] * 20_000 > accesses as u64).collect();
    let cold: Vec<usize> = (1..chunks.len()).filter(|c| !hot.contains(c)).collect();
    let first = base + chunks[0].lines;
    // to begin with, inside: those that miss most for their size
    let (mut kept, mut room) = (Vec::new(), inside);
    let movable: Vec<bool> = chunks.iter().map(|c| can_go_inside(&c.name) && !c.name.ends_with('+')).collect();
    let mut dense: Vec<usize> = hot.iter().copied().filter(|&c| movable[c]).collect();
    dense.sort_by(|&a, &b| (by[b] * chunks[a].lines as u64).cmp(&(by[a] * chunks[b].lines as u64)));
    for c in dense {
        if chunks[c].lines <= room {
            room -= chunks[c].lines;
            kept.push(c);
        }
    }
    println!("{} sections to place, {} KB", hot.len(), hot.iter().map(|&c| chunks[c].lines).sum::<u32>() / 64);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let best = std::thread::scope(|s| {
        let runs: Vec<_> = (1..=4u64).map(|seed| {
            let (hot, cold, chunks, traces, kept, movable) = (&hot, &cold, &chunks, &traces, &kept, &movable);
            s.spawn(move || {
                let mut x = seed * 0x9E37_79B9_7F4A_7C15;
                let mut rnd = move |n: usize| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    (x >> 20) as usize % n
                };
                let mut place = vec![0u32; total as usize];
                place[..chunks[0].lines as usize].iter_mut().enumerate().for_each(|(k, p)| *p = base + k as u32);
                let mut cost = |order: &[usize], kept: &[usize]| {
                    lay(order, chunks, first, &mut place);
                    for &c in kept {
                        let at = (chunks[c].start - base) as usize;
                        place[at..at + chunks[c].lines as usize].fill(INSIDE);
                    }
                    let end = first + order.iter().map(|&c| chunks[c].lines).sum::<u32>();
                    lay(cold, chunks, end, &mut place);
                    misses(traces, &place, |_, _| ())
                };
                let mut kept = kept.clone();
                let mut order: Vec<usize> = hot.iter().copied().filter(|c| !kept.contains(c)).collect();
                let mut now = cost(&order, &kept);
                let (gathered, mut best, mut tries) = (now, (now, order.clone(), kept.clone()), 0);
                let t0 = std::time::Instant::now();
                while std::time::Instant::now() < until {
                    let left = 1.0 - t0.elapsed().as_secs_f64() / seconds as f64;
                    let (mut next, mut held) = (order.clone(), kept.clone());
                    if inside > 0 && rnd(4) == 0 {
                        // one comes inside, in the place of as many as it takes
                        let i = rnd(next.len());
                        if movable[next[i]] && chunks[next[i]].lines <= inside {
                            held.push(next.remove(i));
                        }
                        while held.iter().map(|&c| chunks[c].lines).sum::<u32>() > inside {
                            let out = held.remove(rnd(held.len()));
                            next.insert(rnd(next.len() + 1), out);
                        }
                    } else if rnd(3) == 0 {
                        let (a, b) = (rnd(next.len()), rnd(next.len()));
                        next.swap(a, b);
                    } else {
                        // one, or a few neighbours, elsewhere
                        let n = 1 + rnd(3).min(next.len() - 2);
                        let from = rnd(next.len() - n + 1);
                        let moved: Vec<usize> = next.drain(from..from + n).collect();
                        let to = rnd(next.len() + 1);
                        next.splice(to..to, moved);
                    }
                    let c = cost(&next, &held);
                    tries += 1;
                    // a little worse is accepted at the start, less and less
                    if (c as f64) < now as f64 + best.0 as f64 * 0.02 * left * left * (rnd(1000) as f64 / 1000.0) {
                        (order, kept, now) = (next, held, c);
                        if now < best.0 {
                            best = (now, order.clone(), kept.clone());
                        }
                    }
                }
                println!("gathered {}, best {} after {} tries", gathered, best.0, tries);
                best
            })
        }).collect();
        runs.into_iter().map(|r| r.join().unwrap()).min().unwrap()
    });
    println!("{} misses, from {}: {:.1} % fewer", best.0, start, 100.0 - best.0 as f64 * 100.0 / start as f64);
    let mut text = String::from("/* The functions a frame goes through, in an order with few code cache misses. Made by emu/cli/src/bin/code-order.rs: see there. */\n.text : {\n");
    let mut seen = HashMap::new();
    for c in std::iter::once(0).chain(best.1) {
        if seen.insert(chunks[c].pattern.clone(), ()).is_none() {
            text += &format!(" {}\n", chunks[c].pattern);
        }
    }
    text += "}\n";
    if inside > 0 {
        let lines: u32 = best.2.iter().map(|&c| chunks[c].lines).sum();
        println!("{} sections inside, {} bytes", best.2.len(), lines * 16);
        let mut names: Vec<String> = best.2.iter().map(|&c| format!("  {}\n", chunks[c].pattern)).collect();
        names.sort();
        names.dedup();
        let script = format!("/* The functions that run from on-chip RAM, copied there by apx::internal::load(). Made by emu/cli/src/bin/code-order.rs: see there. */\n\
            MEMORY {{ INTERNAL (rwx) : ORIGIN = {:#x}, LENGTH = {} }}\nSECTIONS {{\n .internal : ALIGN(16) {{\n  __internal_start = .;\n{}  . = ALIGN(16); __internal_end = .;\n }} > INTERNAL AT> PROGRAM\n\
            __internal_source = LOADADDR(.internal);\n}} INSERT AFTER .rodata;\n", inside_at, inside * 16, names.concat());
        fs::write(std::path::Path::new(&out).with_file_name("code-inside.ld"), script).expect("code-inside.ld");
    }
    fs::write(out, text).expect("the order file");
}
