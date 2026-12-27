//! The start through the BootROM, and its hidden first KiB (dumps/bootrom-hidden.bin). They need `dumps/`, `testdata/` and python3.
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
    // the stock application, 508,928 bytes at 6 MHz: 0.68 s
    run(&mut e, 0.6);
    assert!(e.pc >= ROM_BASE, "{:x}", e.pc);
    run(&mut e, 0.4);
    assert_eq!((sources(&e), e.stop_reason), ((std::vec![5], true), RUNNING));
    assert!(e.pc >= DDR_BASE || e.pc < SRAM_SIZE, "{:x}", e.pc);
}
/// The three commands of a NAND flash that the ROM sends before it reads the header are its own business: nothing is said of them.
#[test]
fn the_roms_nand_commands_are_not_reported() {
    let mut e = camera(Some(&file("dumps/stock-flash.bin")), None);
    run(&mut e, 0.3);
    assert!(!e.host.0.iter().any(|l| l.contains("SPI flash command")), "{:?}", e.host.0);
    assert!(!e.host.0.iter().any(|l| l.contains("BootROM: no header") || l.contains("passed over")));
}
/// The least header the reference gives (docs/hardware/soc/boot.md, "The header"), with a program of one instruction for the on-chip RAM.
fn least_image(change: impl Fn(&mut [u8])) -> Vec<u8> {
    let mut image = std::vec![0xff; FLASH_SIZE as usize];
    image[..1024].fill(0);
    image[0x002] = 2;
    image[0x004..0x008].copy_from_slice(b"BLDR");
    (image[0x009], image[0x00a]) = (1, 4);
    for (n, word) in [0x2000u32, 1, 1, 0x2000].into_iter().enumerate() {
        image[0x020 + 4 * n..][..4].copy_from_slice(&word.to_le_bytes());
    }
    image[0x039] = 8;
    image[0x03c..0x040].copy_from_slice(&[0x0f, 0xc0, 0x13, 0x03]);
    image[0x040] = 5;
    image[0x1fe..0x200].copy_from_slice(&[0x55, 0xaa]);
    change(&mut image); // sector 1 is the program: 0, a jump to itself
    image
}
#[test]
fn the_least_header_starts_its_program() {
    let mut e = camera(Some(&least_image(|_| {})), None);
    run(&mut e, 0.01);
    assert_eq!((sources(&e).0, e.pc, e.stop_reason), (std::vec![5], 0x2000, RUNNING), "{:?}", e.host.0);
    // with 55 aa at 0x00e in place of 0x1fe too
    let mut e = camera(Some(&least_image(|i| (i[0x1fe], i[0x1ff], i[0x00e], i[0x00f]) = (0, 0, 0x55, 0xaa))), None);
    run(&mut e, 0.01);
    assert_eq!((sources(&e).0, e.pc), (std::vec![5], 0x2000));
}
/// A sector the ROM passes over, and why, by the bytes it compares.
#[test]
fn a_header_passed_over_is_said_with_the_reason() {
    let unsigned = |i: &mut [u8]| i[0x1fe] = 0;
    let summed = |i: &mut [u8]| i[0x00a] = 0;
    let other = |i: &mut [u8]| i[0x004] = b'b';
    for (change, why) in [
        (&unsigned as &dyn Fn(&mut [u8]), "BootROM: the header is passed over: no 55 aa at 0x1fe (00 aa) nor at 0x00e (00 00)"),
        (&summed, "BootROM: the header is passed over: its 512 bytes add up to"),
        (&other, "BootROM: no header in the sector read: bytes 0x002 to 0x007 are 02 00 62 4c 44 52, not 02 00 and BLDR; it ends with 55 aa: taken for a partition table"),
    ] {
        let mut e = camera(Some(&least_image(change)), None);
        run(&mut e, 0.01);
        assert_eq!(sources(&e).0, std::vec![5, 4, 3, 2, 1]);
        assert!(e.host.0.iter().any(|l| l.starts_with(why)), "{:?}", e.host.0);
    }
    // the sum left in: a header whose bytes add up to 0 starts
    let mut e = camera(Some(&least_image(|i| (i[0x00a], i[0x008]) = (0, 0u8.wrapping_sub(i[..512].iter().fold(0u8, |s, b| s.wrapping_add(*b))).wrapping_add(4)))), None);
    run(&mut e, 0.01);
    assert_eq!((sources(&e).0, e.pc), (std::vec![5], 0x2000), "{:?}", e.host.0);
    // without the read command at 0x03f the chip is sent 00: nothing comes, and the ROM enters what it did not load all the same
    let mut e = camera(Some(&least_image(|i| i[0x03f] = 0)), None);
    run(&mut e, 0.01);
    assert_eq!(sources(&e).0, std::vec![5]);
    assert!(e.host.0.iter().any(|l| l.starts_with("SPI flash command 00 is not modelled")) && e.pc != 0x2000, "{:?}", e.host.0);
}
/// What a launch over USB finds of the panel (panel.rs, `stock_left`): the stock firmware, run here to its menu, has the panel awake, on,
/// inverted, with its pulses, and a launch into RAM starts so. That nothing changes it afterwards is read in the firmware's code, not run
/// here; and the backlight, on at the menu, was read dark on the camera in the loader (soc.rs, `soc_init`).
#[test]
fn the_stock_firmware_leaves_the_panel_as_a_launch_finds_it() {
    let state = |e: &Emu<Log>| (e.te_on(), e.panel.is_awake_on_inverted());
    let mut e = camera(Some(&file("dumps/stock-flash.bin")), None);
    assert_eq!(state(&e), (false, (false, false, false)), "at power-on: asleep, off");
    run(&mut e, 2.0);
    assert_eq!(state(&e), (true, (true, true, true)));
    assert_eq!(state(&Emu::new(Log::default())), state(&e));
    assert!(e.backlight() && !Emu::new(Log::default()).backlight());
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
        run(&mut e, 2.0); // longer than the watchdog (1.82 s)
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
    // the PSRAM has to be started again before it answers; what it held is still there then
    assert_eq!((e.pc, e.stop_reason, e.mem(DDR_BASE + 0x30_0000, 4), &e.ddr()[0x30_0000..0x30_0004]), (stock::ROM_RESET, RUNNING, None, &b"kept"[..]));
    run(&mut e, 0.1);
    assert_eq!(sources(&e), (std::vec![5], true));
    assert_eq!(e.mem(DDR_BASE + 0x30_0000, 4), Some(&b"kept"[..]));
}

#[test]
fn the_hidden_part_runs_but_reads_as_zeros() {
    // r5 = the OR of the 256 words from 0x100000, r6 = their number; then the routine 0x100174 is called, which does nothing with this r4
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
    e.spi_arrive(true);
    let block: Vec<u8> = e.mem(DDR_BASE + 0x1000, 512).unwrap().iter().zip(&flash).map(|(a, b)| a ^ b).collect();
    assert_eq!(block[..12], [0x78, 0x56, 0x34, 0x12, 0x3c, 0x2b, 0x1a, 0x09, 0x9e, 0x15, 0x8d, 0x04]);
    assert_eq!(e.spr_peek(0x9268), 0xc42b_45db);
}
/// Measured on the camera at 144 MHz: 344,064 bytes in 464, 310, 233 and 156 ms with dividers of 5, 3, 2 and 1, all right; wrong with 0.
#[test]
fn a_block_of_the_flash_takes_its_time() {
    let flash = file("dumps/stock-flash.bin");
    for (divider, us) in [(5, 5461), (3, 3641), (2, 2731), (1, 1820), (0, 910)] {
        let mut e = program(&[0]); // jumps to itself
        e.load_flash(&flash);
        let mut set = |list: &[(u32, u32)]| list.iter().for_each(|&(s, v)| e.spr_write(s, v));
        set(&[(0x9000, 0x4000), (0x9000, 0), (0x924c, divider)]);
        for b in [3, 0, 0, 0] {
            set(&[(0x9250, b), (0x9244, 1)]);
        }
        set(&[(0x9000, 0x02), (0x900c, 0x85), (0x9254, 4096 / 4 - 1), (0x9258, DDR_BASE + 0x1000), (0x9244, 0x2_0002)]);
        let (from, hz) = (e.now(), e.cpu_hz as f64);
        while e.spr_read(0x9248) & 2 == 0 {
            assert!(e.mem(DDR_BASE + 0x1000, 4096).unwrap().iter().all(|&b| b == 0));
            e.run(e.cycles + 1000);
        }
        let took = (e.now() - from) * 1e6 * hz / 144e6;
        assert!((took - us as f64).abs() < 20.0, "{divider}: {took} us");
        assert_eq!(e.mem(DDR_BASE + 0x1000, 4096).unwrap() == &flash[..4096], divider != 0 || hz < 144e6);
    }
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

/// The numbers of a JSON text, in order.
fn numbers(text: &str) -> Vec<u32> {
    text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}
/// The runs made on the camera (testdata/bootrom-runs.jsonl: those of the hidden KiB's analysis that got as far as the jump): each entered the ROM at one address with known registers and was
/// stopped by a timer some instructions later. The same runs here must come by the same place with the same registers, flags and memory.
#[test]
fn the_runs_made_on_the_camera_come_out_the_same() {
    const AREA: u32 = DDR_BASE + 0x10_0000;
    let pattern: Vec<u8> = (AREA..AREA + 0x20_0000).step_by(4).flat_map(|a| (0x0800_0000 | (a - DDR_BASE) >> 2).to_le_bytes()).collect();
    let text = String::from_utf8(file("emu/core/testdata/bootrom-runs.jsonl")).unwrap();
    let mut e = Emu::new(Log::default());
    let (mut same, mut wrong) = (0, Vec::new());
    // {"t": "...", "key": "1000ec/0/200", "result": {"v": 80, "epc": 1048820, "sr": 49280, "d": {"1": [34668800, 34668792]}, "n": 1, "ch": [[34668792, 34668800]]}, ...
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

// ---- a program stored scrambled (re/bootrom-hidden.md, "How a scrambled program starts")

/// The word at 0x10017c, which says what 0x100174 does before a read: `l.andi r4,r4,3`, seen on the camera, and not `l.addi r4,r0,0`, as first listed.
const SWITCH_WORD: u32 = 0x10_017c;
const NEVER: u32 = 0x9c80_0000;
const BY_FLAGS: u32 = 0xa484_0003;

/// tools/scramble.py, all in memory.
fn scrambled(image: &[u8], options: &[&str]) -> Vec<u8> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/scramble.py");
    let mut p = Command::new("python3").args([script, "-", "-"]).args(options).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("python3");
    p.stdin.take().unwrap().write_all(image).unwrap();
    let mut out = Vec::new();
    p.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    assert!(p.wait().unwrap().success() && out.len() == image.len());
    out
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum From {
    Flash,
    Card,
}
/// Switched on with this image, up to the jump from the header routine to the program (0x100728).
fn up_to_the_jump(image: &[u8], from: From, word: u32, port: u32) -> Emu<Log> {
    let mut e = Emu::new(Log::default());
    let mut lab = LabOptions { spr: std::vec![(0x9940, port)], ..Default::default() };
    match from {
        From::Flash => e.load_flash(image),
        From::Card => lab.sd_image = Some(image.to_vec()),
    }
    e.set_lab(lab);
    e.stock_reset();
    e.hidden_word = Some((SWITCH_WORD, word));
    while e.pc != 0x10_0728 && e.now() < 1.0 && e.stop_reason == RUNNING {
        e.run(e.cycles + 1);
    }
    e
}
/// A header without code or settings of its own but how the flash is read, and a program of three sectors, not a multiple of the ROM's
/// buffers: it goes to on-chip RAM 0x2000, is entered at 0x2004, puts 0x600d in r10 and stays there; the rest is not zeros, to be compared.
fn small_image() -> Vec<u8> {
    let mut image = std::vec![0u8; 0x1000];
    image[2..8].copy_from_slice(b"\x02\0BLDR");
    (image[9], image[510], image[511]) = (1, 0x55, 0xaa);
    for (n, w) in [0x2000u32, 2, 3, 0x2004, 0x89ab_cdef, 0, 0x800, 0x0313_c00f, 5, 0, 0].iter().enumerate() {
        image[0x20 + 4 * n..][..4].copy_from_slice(&w.to_le_bytes());
    }
    image[11] = image[..512].iter().fold(0u8, |s, b| s.wrapping_sub(*b));
    for (n, w) in [0xffff_ffffu32, 0xa940_600d, 0].iter().chain(std::iter::repeat(&0x1234_5678)).take(3 * 128).enumerate() {
        image[0x400 + 4 * n..][..4].copy_from_slice(&w.wrapping_add(if n > 2 { n as u32 } else { 0 }).to_le_bytes());
    }
    image
}
/// What the code does here. Never tried on a camera.
#[test]
fn a_headers_code_in_a_partition_reads_from_the_headers_sector() {
    // the header's code reads the sector behind the header to on-chip 0x1000: read(to, m32(0x4f84) + 1, 1, 0)
    let code = [
        0xd7e1_4ffcu32, 0x9c21_fffc, 0xa8e4_0000, 0x8480_4f84, 0x9c84_0001, 0xa860_1000, 0x9ca0_0001, 0x9cc0_0000, 0x4800_3800, 0xa960_0000,
        0x9c21_0004, 0x8521_fffc, 0x4400_4800,
    ];
    let mut image = small_image();
    image[10] |= 1;
    for (n, w) in code.iter().enumerate() {
        image[0x4c + 4 * n..][..4].copy_from_slice(&w.to_le_bytes());
    }
    image[0x200..0x204].copy_from_slice(b"here");
    image[11] = 0;
    image[11] = image[..512].iter().fold(0u8, |s, b| s.wrapping_sub(*b));
    for partition in [0usize, 64] {
        let mut card = std::vec![0u8; 4 << 20];
        if partition != 0 {
            card[0x1be + 4] = 0x0c;
            card[0x1be + 8..][..4].copy_from_slice(&(partition as u32).to_le_bytes());
            card[0x1be + 12..][..4].copy_from_slice(&8000u32.to_le_bytes());
            (card[510], card[511]) = (0x55, 0xaa);
        }
        card[partition * 512..][..image.len()].copy_from_slice(&image);
        let mut e = camera(None, Some(card));
        run(&mut e, 0.1);
        assert_eq!((e.mem(0x1000, 4).unwrap(), e.mem(0x4f84, 4).unwrap(), e.r[10]), (&b"here"[..], &(partition as u32).to_le_bytes()[..], 0x600d), "{partition}");
    }
}
const THIRD: [&str; 2] = ["--third", "13579bdf"];
const PORT: [&str; 2] = ["--port", "2468ace1"];

/// From the flash: the ROM's code, and the key as measured on the camera.
#[test]
fn a_scrambled_flash_starts() {
    let stock = file("dumps/stock-flash.bin");
    let small = small_image();
    // (the stock one, 330 times as long, below)
    for (plain, to, at, length) in [(&small, 0x2000, 0x400, 1536)] {
        let whole = |e: &Emu<Log>| e.pc == 0x10_0728 && e.mem(to, length).unwrap() == &plain[at..][..length as usize];
        for word in [NEVER, BY_FLAGS] {
            let say = |what: &str, e: &Emu<Log>| {
                std::println!("{length} bytes, {word:08x}, {what}: plain in the RAM {}, 9268 {:08x}, 9000 {:08x}, pc {:x}", whole(e), e.spr_peek(0x9268), e.spr_peek(0x9000), e.pc)
            };
            let e = up_to_the_jump(plain, From::Flash, word, 0);
            say("plain", &e);
            assert!(whole(&e) && e.spr_peek(0x9268) == 0);
            // the third part of the key in the header, whatever the port gives; then from the port
            for (options, port) in [(THIRD, 0), (THIRD, 0x2468_ace1), (PORT, 0x2468_ace1)] {
                let e = up_to_the_jump(&scrambled(plain, &options), From::Flash, word, port);
                say(options[0], &e);
                assert_eq!(whole(&e), word == BY_FLAGS);
                assert_eq!(e.spr_peek(0x9000) & 0x20, 0, "the switch is off again");
            }
            // another key than the one it was made with
            let e = up_to_the_jump(&scrambled(plain, &PORT), From::Flash, word, 0x2468_ace0);
            say("wrong port", &e);
            assert!(!whole(&e));
            let mut wrong = scrambled(plain, &THIRD);
            wrong[0x34] ^= 1;
            assert!(!whole(&up_to_the_jump(&wrong, From::Flash, word, 0)));
        }
    }
    // and they run: the small one, and the stock one up to its memory test and beyond, its bootstrap scrambled too
    let mut e = up_to_the_jump(&scrambled(&small, &THIRD), From::Flash, BY_FLAGS, 0);
    run(&mut e, 0.001);
    assert_eq!((e.r[10], e.pc), (0x600d, 0x2008));
    for options in [&THIRD[..], &["--third", "13579bdf", "--bootstrap"]] {
        let mut e = up_to_the_jump(&scrambled(&stock, options), From::Flash, BY_FLAGS, 0);
        assert_eq!(e.mem(DDR_BASE, 994 * 512).unwrap(), &stock[0x2200..][..994 * 512]);
        run(&mut e, 0.3);
        assert_eq!((sources(&e), e.stop_reason), ((std::vec![5], true), RUNNING));
        assert!(e.pc >= DDR_BASE || e.pc < SRAM_SIZE, "{:x}", e.pc);
    }
}
/// From the card, only what the ROM's code does: it makes the same key and sets the same switch around the card's reads. The card's data
/// does not go through it (measured on the camera, re/bootrom-hidden/cardkey.py), so it is loaded as it is on the card.
#[test]
fn a_scrambled_card_gets_the_same_key() {
    let plain = small_image();
    for (options, port, key) in [(THIRD, 0, 0x13579bdf), (PORT, 0x2468_ace1, 0x2468_ace1 ^ 0x5e06_51f1)] {
        let image = scrambled(&plain, &options);
        for word in [NEVER, BY_FLAGS] {
            let e = up_to_the_jump(&image, From::Card, word, port);
            assert_eq!((e.pc, sources(&e).0), (0x10_0728, std::vec![5, 4, 3, 2]));
            assert_eq!(e.mem(0x2000, 1536).unwrap(), &image[0x400..][..1536]);
            let key = if word == BY_FLAGS { 2 ^ 0x89ab_cdef ^ key } else { 0 };
            assert_eq!((e.spr_peek(0x9268), e.spr_peek(0x9000)), (key, 0), "{options:?} {word:08x}");
        }
    }
    let mut e = up_to_the_jump(&plain, From::Card, BY_FLAGS, 0);
    run(&mut e, 0.001);
    assert_eq!((e.r[10], e.pc), (0x600d, 0x2008));
}

/// The ROM's copies of the factory words are those read on a camera, and the stock bootstrap makes the battery's reference of the second.
#[test]
fn the_factory_words_are_those_of_the_camera_read() {
    let mut e = camera(Some(&file("dumps/stock-flash.bin")), None);
    run(&mut e, 1.0);
    assert_eq!(e.mem(0x4fa4, 12).unwrap(), [0xf1, 0x51, 0x06, 0x5e, 0x43, 0, 0, 0, 0, 0, 0, 0xce]);
    assert_eq!(e.mem(0x1fec, 4).unwrap(), 804u32.to_le_bytes());
}

/// A program of the flash that does not tell the PMIC to keep the camera on: the camera stays on here, and the log says what a
/// camera would do. The stock firmware does tell it, and nothing is said.
#[test]
fn a_flash_program_that_does_not_secure_the_supplies_is_told() {
    let said = |e: &Emu<Log>| e.host.0.iter().any(|l| l.contains("would turn off when POWER is let go"));
    let mut image = small_image();
    // its three instructions become: stop the watchdog (0x880c = 0x5500), then stay
    for (n, w) in [0xa860_5500u32, 0xc000_180c | 0x11 << 21, 0].iter().enumerate() {
        image[0x404 + 4 * n..][..4].copy_from_slice(&w.to_le_bytes());
    }
    let mut e = camera(Some(&image), None);
    run(&mut e, 1.2);
    assert_eq!(e.stop_reason, RUNNING);
    assert!(said(&e));
    let mut e = camera(Some(&file("dumps/stock-flash.bin")), None);
    run(&mut e, 1.2);
    assert!(!said(&e));
}
