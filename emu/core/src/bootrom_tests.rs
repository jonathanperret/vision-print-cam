//! The start through the BootROM, and its hidden first KiB (hidden.rs). They need `dumps/`, `re/bootrom-hidden/` and python3.
extern crate std;
use crate::lab::LabOptions;
use crate::*;
use std::string::{String, ToString};
use std::vec::Vec;

/// Keeps the log.
#[derive(Default)]
struct Log(Vec<String>);
impl Host for Log {
    fn log(&mut self, _: u64, _: u32, message: fmt::Arguments) {
        self.0.push(message.to_string());
    }
    fn uart_line(&mut self, _: u64, line: &[u8]) {
        self.0.push(std::format!("uart: {}", String::from_utf8_lossy(line)));
    }
    fn audio(&mut self, _: &[i16], _: u32) {}
}
fn file(name: &str) -> Vec<u8> {
    let path = std::format!("{}/../../{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}
/// A camera switched on with this flash and this card.
fn camera(flash: Option<&[u8]>, card: Option<Vec<u8>>) -> Emu<Log> {
    let mut e = Emu::new(Log::default());
    e.load_rom(&file("dumps/bootrom.bin"));
    if let Some(flash) = flash {
        e.load_flash(flash);
    }
    if card.is_some() {
        e.set_lab(LabOptions { sd_image: card, ..Default::default() });
    }
    e.stock_reset();
    e
}
/// A program in RAM: these instructions, on the BootROM's stack.
fn program(code: &[u32]) -> Emu<Log> {
    let mut e = Emu::new(Log::default());
    e.load_rom(&file("dumps/bootrom.bin"));
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
    e.mem_mut(DDR_BASE, bytes.len() as u32).unwrap().copy_from_slice(&bytes);
    e.enter(DDR_BASE, 0);
    e
}
fn run(e: &mut Emu<Log>, seconds: f64) {
    let end = e.now() + seconds;
    while e.now() < end && e.stop_reason == RUNNING {
        e.step_slice();
    }
}
/// The start-up sources tried, in order, and whether the memory chip was found: the stock bootstrap runs.
fn sources(e: &Emu<Log>) -> (Vec<u32>, bool) {
    let tried = e.host.0.iter().filter_map(|l| l.strip_prefix("BootROM: start-up source ")?.split(',').next()?.parse().ok()).collect();
    (tried, e.host.0.iter().any(|l| l == "uart: pass"))
}

#[test]
fn a_valid_flash_starts() {
    let mut e = camera(Some(&file("dumps/stock-flash.bin")), None);
    assert_eq!(e.pc, stock::ROM_RESET);
    run(&mut e, 0.3);
    assert_eq!((sources(&e), e.stop_reason), ((std::vec![5], true), RUNNING));
    assert!(e.pc >= DDR_BASE || e.pc < SRAM_SIZE, "{:x}", e.pc);
}
#[test]
fn a_valid_flash_goes_before_the_card() {
    let image = file("dumps/stock-flash.bin");
    let mut e = camera(Some(&image), Some(image.clone()));
    run(&mut e, 0.1);
    assert_eq!(sources(&e), (std::vec![5], true));
}
/// What the code does here. Never tried on a camera.
#[test]
fn an_invalid_flash_starts_the_card() {
    // the same header is looked for on the card: the stock flash image, from the card's first sector
    let mut e = camera(None, Some(file("dumps/stock-flash.bin")));
    run(&mut e, 0.1);
    assert_eq!(sources(&e), (std::vec![5, 4, 3, 2], true));
    assert!(e.sd_counts().unwrap().1 > 100);
}
#[test]
fn an_invalid_flash_ends_in_the_usb_loader() {
    let mut damaged = file("dumps/stock-flash.bin");
    damaged[4] ^= 1; // the B of BLDR
    for (flash, card) in [(None, None), (Some(&damaged[..]), None), (None, Some(std::vec![0; 1 << 20]))] {
        let mut e = camera(flash, card);
        run(&mut e, 5.0); // longer than the watchdog
        assert_eq!((sources(&e), e.stop_reason), ((std::vec![5, 4, 3, 2, 1], false), RUNNING));
        assert!(e.host.0.iter().any(|l| l == "BootROM loader entered, stack 00004f6c"), "{:?}", e.host.0);
        assert!((ROM_BASE..ROM_BASE + 0x4800).contains(&e.pc), "{:x}", e.pc);
    }
}
#[test]
fn the_watchdog_restarts_through_the_bootrom() {
    // l.ori r3,r0,0x39; l.mtspr r0,r3,0x880c; l.j to itself
    let mut e = program(&[0xa860_0039, 0xc220_180c, 0]);
    e.load_flash(&file("dumps/stock-flash.bin"));
    e.mem_mut(DDR_BASE + 0x30_0000, 4).unwrap().copy_from_slice(b"kept");
    run(&mut e, 0.1);
    assert_eq!(e.stop_reason, STOP_WDT_RESET);
    e.watchdog_restart();
    assert_eq!((e.pc, e.stop_reason, e.mem(DDR_BASE + 0x30_0000, 4).unwrap()), (stock::ROM_RESET, RUNNING, &b"kept"[..]));
    run(&mut e, 0.1);
    assert_eq!(sources(&e), (std::vec![5], true));
}

#[test]
fn the_hidden_part_runs_but_reads_as_zeros() {
    // r5 = the OR of the 256 words from 0x100000, r6 = their number; then the routine 0x100174 is called, which does nothing
    let mut e = program(&[
        0x1880_0010, 0xa8a0_0000, 0xa8c0_0000, // l.movhi r4,0x10; l.ori r5,r0,0; l.ori r6,r0,0
        0x84e4_0000, 0xe0a5_3804, 0x9c84_0004, 0x9cc6_0001, // l.lwz r7,0(r4); l.or r5,r5,r7; l.addi r4,r4,4; l.addi r6,r6,1
        0xbc26_0100, 0x13ff_fffb, // l.sfnei r6,256; l.bf to the load
        0x1900_0010, 0xa908_0174, 0x4800_4000, // l.movhi r8,0x10; l.ori r8,r8,0x174; l.jalr r8
        0xa940_0001, 0, // l.ori r10,r0,1; l.j to itself
    ]);
    run(&mut e, 0.01);
    assert_eq!((e.r[5], e.r[6], e.r[10], e.r[1], e.stop_reason), (0, 256, 1, LOADER_SP, RUNNING), "{:?}", e.host.0);
    assert!(e.mem(ROM_BASE, 0x400).unwrap().iter().all(|&b| b == 0));
}
#[test]
fn the_key_routine_writes_the_registers_seen_on_the_camera() {
    let mut e = program(&[]);
    e.enter(ROM_BASE + 0x1c4, 0x1234_5678); // r3 = the key, r9 = where a program returns to
    e.spr_poke(0x9000, 0x0111_5084);
    run(&mut e, 0.01);
    assert_eq!((e.spr_peek(0x9268), e.spr_peek(0x9264), e.spr_peek(0x9000), e.stop_reason), (0x1234_5678, 0xeff4_3caf, 0x0111_50a4, STOP_RETURN));
}
/// The values are the camera's (re/bootrom-hidden/keytest.py): the flash read from 0 with this key, by DMA and byte by byte.
#[test]
fn the_flash_key_changes_what_is_read_as_on_the_camera() {
    let flash = file("dumps/stock-flash.bin");
    let start = |key_on: u32, sent: &[u32]| {
        let mut e = program(&[]);
        e.load_flash(&flash);
        for (s, v) in [(0x9000, 0x4000), (0x9000, 0), (0x9264, 0xeff4_3caf), (0x9268, 0x1234_5678)] {
            e.spr_write(s, v);
        }
        e.spr_write(0x9000, key_on);
        for &b in sent {
            e.spr_write(0x9250, b);
            e.spr_write(0x9244, 1);
        }
        e
    };
    let command = [3, 0, 0, 0];
    // what is sent is left alone, and makes no step
    let mut e = start(0x20, &command);
    assert_eq!(e.spr_peek(0x9268), 0x1234_5678);
    e.spr_write(0x9000, 0xa0);
    let bytes: Vec<u8> = (0..8).map(|n| {
        e.spr_write(0x9250, 0xff);
        e.spr_write(0x9244, 1);
        e.spr_peek(0x9250) as u8 ^ flash[n]
    }).collect();
    assert_eq!(bytes, [0x3c, 0x9e, 0xcf, 0x30, 0x98, 0xcc, 0x66, 0xb3]);

    let mut e = start(0, &command);
    for (s, v) in [(0x9000, 0x22), (0x900c, 0x85), (0x9254, 512 / 4 - 1), (0x9258, DDR_BASE + 0x1000), (0x9244, 2)] {
        e.spr_write(s, v);
    }
    let block: Vec<u8> = e.mem(DDR_BASE + 0x1000, 512).unwrap().iter().zip(&flash).map(|(a, b)| a ^ b).collect();
    assert_eq!(block[..12], [0x78, 0x56, 0x34, 0x12, 0x3c, 0x2b, 0x1a, 0x09, 0x9e, 0x15, 0x8d, 0x04]);
    assert_eq!(e.spr_peek(0x9268), 0xc42b_45db);
}
/// As seen on the camera, with these three addresses (re/bootrom-hidden/rfe.py, regcmp.py): 0x100054 and 0x100074 are an `l.rfe`, which goes where
/// SPR 0x40 points, also outside an interrupt; a run entered at 0x100070 passes into the second.
#[test]
fn the_words_at_100054_and_100074_are_l_rfe() {
    for (from, path) in [(0x54, &[0x54][..]), (0x74, &[0x74]), (0x70, &[0x70, 0x74])] {
        for to in [0x0220_0000, 0x0224_0000, 0x0218_0000] {
            let mut e = program(&[]);
            e.enter(ROM_BASE + from, 0);
            e.spr_poke(0x40, to);
            let mut went = Vec::new();
            while went.last() != Some(&to) && went.len() < 5 {
                went.push(e.pc);
                e.run(e.cycles + 1);
            }
            std::println!("{:x} with SPR 40 = {to:x}: {went:x?}", ROM_BASE + from);
            assert_eq!(went, path.iter().map(|o| ROM_BASE + o).chain([to]).collect::<Vec<_>>());
            assert_eq!(e.spr_peek(0x40), stock::ROM_RESET);
        }
    }
}
#[test]
fn hidden_rs_is_current() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/hidden_rom.py");
    assert!(std::process::Command::new("python3").args([script, "--check"]).status().expect("python3").success());
}

/// The numbers of a JSON text, in order.
fn numbers(text: &str) -> Vec<u32> {
    text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}
/// The runs made on the camera (re/bootrom-hidden/history.jsonl, by sweep.py): each entered the ROM at one address with known registers and was
/// stopped by a timer some instructions later. The same runs here must come by the same place with the same registers, flags and memory.
#[test]
fn the_runs_made_on_the_camera_come_out_the_same() {
    const AREA: u32 = DDR_BASE + 0x10_0000;
    let pattern: Vec<u8> = (AREA..AREA + 0x20_0000).step_by(4).flat_map(|a| (0x0800_0000 | (a - DDR_BASE) >> 2).to_le_bytes()).collect();
    let text = String::from_utf8(file("re/bootrom-hidden/history.jsonl")).unwrap();
    let mut e = Emu::new(Log::default());
    e.load_rom(&file("dumps/bootrom.bin"));
    let (mut same, mut wrong) = (0, Vec::new());
    // {"t": "...", "key": "1000ec/0/200", "result": {"v": 80, "epc": 1048820, "sr": 49280, "d": {"1": [34668800, 34668792]}, "n": 1, "ch": [[34668792, 34668800]]}, ...
    // (the other results in there have no "v": they are not runs of sweep.py)
    for line in text.lines().filter(|l| l.contains("\"result\": {\"v\": ")) {
        let Some((key, result)) = line.split_once("\"key\": \"").and_then(|(_, l)| l.split_once("\", \"result\": {")) else { continue };
        let result = result.split('}').take(2).collect::<Vec<_>>().join("}");
        let hex: Vec<u32> = key.split('/').map(|n| u32::from_str_radix(n, 16).unwrap()).collect();
        let (head, rest) = result.split_once("\"d\": ").unwrap();
        let (registers, changes) = rest.split_once("\"n\": ").unwrap();
        let (head, changes) = (numbers(head), numbers(changes));
        let (stopped, flags) = (head[1], head[2]);
        if head[0] != 0x50 || (DDR_BASE..AREA).contains(&stopped) {
            continue; // stopped before the jump, in the program that makes these runs
        }
        let mut r = [0u32; 32];
        for n in 1..32 {
            r[n as usize] = AREA + if hex[1] == 0 { n } else { 32 - n } * 0x1_0100;
        }
        let mut after = r;
        numbers(registers).chunks(3).for_each(|c| after[c[0] as usize] = c[2]);
        let mut memory = pattern.clone();
        for c in changes[1..].chunks(2).filter(|c| c.len() == 2) {
            memory[(c[0] - AREA) as usize..][..4].copy_from_slice(&c[1].to_le_bytes());
        }
        e.ddr_mut()[0x10_0000..0x30_0000].copy_from_slice(&pattern);
        // the registers as read there from the same program
        for (s, v) in [(0x8848, 0x0100_0003), (0x8850, 0x1300_0001), (0x9000, 0x0111_5084), (0x8878, 0x7fff), (0x8808, 0)] {
            e.spr_poke(s, v);
        }
        e.spr_poke(r[4] as u16, 0); // 0x1001e0 and 0x1001e8, entered with another r4: a register the camera does not have, which reads 0
        (e.r, e.pc, e.f, e.cy, e.stop_reason) = (r, hex[0], hex[2] & 0x200 != 0, false, RUNNING);
        let came_by = (0..64).any(|_| {
            let there = e.pc == stopped && e.r == after && e.f == (flags & 0x200 != 0) && e.ddr()[0x10_0000..0x30_0000] == memory[..];
            e.run(e.cycles + 1);
            there
        });
        if came_by { same += 1 } else { wrong.push((key, stopped)) }
    }
    std::println!("{same} the same, not: {wrong:?}");
    assert!(wrong.is_empty() && same > 1000, "{same} the same, not: {wrong:?}");
}
