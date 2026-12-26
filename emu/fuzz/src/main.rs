//! Fuzzes the USB request handlers of the stock firmware (dumps/stock-flash.bin). The emulator has no USB controller: this program
//! boots the firmware, puts a request where the controller would (packet RAM and status registers), calls the firmware's handler
//! and looks at every load, store and jump it makes. Interrupts are not delivered during a call.
//!   vpc-usbfuzz [control N] [stream N] [cbw]
//! What it cannot show: behaviour that depends on the real controller, on timing, or on interrupts cutting into a handler.
use std::collections::BTreeMap;
use vpc_core::{Emu, Host};

struct Quiet;
impl Host for Quiet {
    fn log(&mut self, _: u64, _: u32, _: std::fmt::Arguments) {}
    fn uart_line(&mut self, _: u64, _: &[u8]) {}
    fn audio(&mut self, _: &[i16], _: u32) {}
}

const RET: u32 = 0x0200_0000 - 4; // return address of our calls: outside every code area
const EP0: u32 = 0x0204_05e4; // endpoint 0 service (setup, data, status stages)
const POLL: u32 = 0x0203_f860; // drive command dispatcher, then the video stream
const INIT: u32 = 0x0203_f5fc; // USB start (r3: 0 drive, 1 webcam)
const RESET: u32 = 0x0203_f388; // bus reset callback
const EP0_STATE: u32 = 0x0208_5419;
const PACKET: u32 = 0x8000; // endpoint 0 packet RAM
const EP1_OUT: u32 = 0x8250; // endpoint 1 OUT packet RAM (0x0204084c)
const CODE: std::ops::Range<u32> = 0x0200_0000..0x0206_9000;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn pick(&mut self, v: &[u32]) -> u32 {
        v[self.next() as usize % v.len()]
    }
}

#[derive(PartialEq, Debug, Clone, Copy)]
enum End {
    Returned(u32),
    Hang,
    Stopped,
    WildJump(u32),
}

struct Fuzz {
    emu: Emu<Quiet>,
    sp: u32,
    /// (store pc) -> lowest and highest address written, an example
    stores: BTreeMap<u32, (u32, u32, String)>,
    loads: BTreeMap<u32, (u32, u32, String)>,
    zero_divides: BTreeMap<u32, (u32, u32, String)>,
    pcs: std::collections::BTreeSet<u32>,
    label: String,
    stop_at: Option<u32>,
    snapshot: (Vec<u8>, Vec<u8>),
}

impl Fuzz {
    /// Calls a function of the firmware, noting its memory accesses.
    fn call(&mut self, f: u32, args: &[u32], limit: u32) -> End {
        for (i, a) in args.iter().enumerate() {
            self.emu.r[3 + i] = *a;
        }
        self.emu.r[1] = self.sp;
        self.emu.r[9] = RET;
        self.emu.pc = f;
        for _ in 0..limit {
            let pc = self.emu.pc;
            if pc == RET || Some(pc) == self.stop_at {
                return End::Returned(self.emu.r[11]);
            }
            if !CODE.contains(&pc) {
                return End::WildJump(pc);
            }
            self.pcs.insert(pc);
            let w = self.emu.peek32(pc);
            let ra = self.emu.r[(w >> 16 & 31) as usize];
            match w >> 26 {
                0x35..=0x37 => {
                    let imm = ((w >> 21 & 31) << 11 | w & 0x7ff) as u16 as i16 as i32 as u32;
                    let a = ra.wrapping_add(imm);
                    if !(self.sp - 0x1000..self.sp).contains(&a) {
                        note(&mut self.stores, pc, a, &self.label);
                    }
                }
                0x38 if matches!(w & 0x30f, 0x309 | 0x30a) && self.emu.r[(w >> 11 & 31) as usize] == 0 => {
                    note(&mut self.zero_divides, pc, 0, &self.label);
                }
                0x21..=0x26 => {
                    let a = ra.wrapping_add(w as u16 as i16 as i32 as u32);
                    if !(self.sp - 0x1000..self.sp).contains(&a) {
                        note(&mut self.loads, pc, a, &self.label);
                    }
                }
                _ => {}
            }
            self.emu.run(self.emu.cycles + 1);
            if self.emu.stop_reason != 0 {
                return End::Stopped;
            }
        }
        End::Hang
    }
    fn restore(&mut self) {
        let (ddr, sram) = &self.snapshot;
        self.emu.ddr_mut().copy_from_slice(ddr);
        self.emu.mem_mut(0, sram.len() as u32).unwrap().copy_from_slice(sram);
        self.emu.stop_reason = 0;
    }
    fn state(&self) -> u8 {
        self.emu.mem(EP0_STATE, 1).unwrap()[0]
    }
    /// One control transfer: setup, then the data stage the firmware asks for. Returns how it ended and the bytes sent back.
    fn control(&mut self, setup: [u8; 8], data: &[u8]) -> (End, usize) {
        self.label = format!("{:02x?} data {:02x?}", setup, &data[..data.len().min(8)]);
        self.emu.mem_mut(EP0_STATE, 1).unwrap()[0] = 0;
        self.emu.mem_mut(PACKET, 8).unwrap().copy_from_slice(&setup);
        self.emu.spr_poke(0xa038, 0);
        self.emu.spr_poke(0xa048, 1);
        let mut sent = 0;
        let mut end = self.call(EP0, &[], 200_000);
        for round in 0..1100 {
            if !matches!(end, End::Returned(_)) {
                return (end, sent);
            }
            match self.state() {
                2 => {
                    // data to the host: each interrupt sends the next packet
                    sent += (self.emu.spr_peek(0x9844) & 0xff) as usize;
                    self.emu.spr_poke(0xa048, 0);
                }
                3 if round == 0 => {
                    let mut p = [0u8; 64];
                    let n = data.len().min(64);
                    p[..n].copy_from_slice(&data[..n]);
                    self.emu.mem_mut(PACKET, 64).unwrap().copy_from_slice(&p);
                    self.emu.spr_poke(0xa048, 1);
                }
                _ => return (end, sent),
            }
            self.emu.spr_poke(0xa038, 0);
            end = self.call(EP0, &[], 200_000);
        }
        (End::Hang, sent)
    }
    fn report(&self) {
        println!("instructions reached: {}", self.pcs.len());
        for (pc, (_, _, ex)) in &self.zero_divides {
            println!("division by zero at {pc:08x}, e.g. {ex}");
        }
        for (name, m) in [("stores", &self.stores), ("loads", &self.loads)] {
            let mut areas: BTreeMap<u32, (u32, u32, u32, u32, String)> = BTreeMap::new();
            for (pc, (lo, hi, ex)) in m {
                if name == "loads" && (0x0206_9000..0x0208_a000).contains(lo) && (0x0206_9000..0x0208_a000).contains(hi) {
                    continue; // constants and variables of the application
                }
                let e = areas.entry(lo >> 8).or_insert((*lo, *hi, *pc, 0, ex.clone()));
                e.0 = e.0.min(*lo);
                e.1 = e.1.max(*hi);
                e.3 += 1;
            }
            println!("{name} outside the stack:");
            for (lo, hi, pc, n, ex) in areas.values() {
                println!("  {lo:08x}..{hi:08x}  {n} places, first pc {pc:08x}, e.g. {ex}");
            }
        }
    }
}
fn note(m: &mut BTreeMap<u32, (u32, u32, String)>, pc: u32, a: u32, label: &str) {
    match m.get_mut(&pc) {
        Some(e) => {
            if a < e.0 || a > e.1 {
                e.0 = e.0.min(a);
                e.1 = e.1.max(a);
                e.2 = label.to_string();
            }
        }
        None => {
            m.insert(pc, (a, a, label.to_string()));
        }
    }
}

fn boot(mode: u32) -> Fuzz {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let mut emu = Emu::new(Quiet);
    let read = |name: &str| std::fs::read(format!("{root}{name}")).expect(name);
    emu.load_rom(&read("dumps/bootrom.bin"), &read("re/bootrom-hidden/bootrom-hidden.bin"));
    emu.load_flash(&read("dumps/stock-flash.bin"));
    emu.stock_reset();
    while emu.now() < 6.0 && emu.stop_reason == 0 {
        emu.set_key_adc(1023);
        emu.step_slice();
    }
    assert_eq!(emu.stop_reason, 0, "the firmware did not boot");
    let sp = emu.r[1] - 0x400;
    let mut f = Fuzz { emu, sp, stores: BTreeMap::new(), loads: BTreeMap::new(), zero_divides: BTreeMap::new(), pcs: Default::default(), label: String::new(), stop_at: None, snapshot: Default::default() };
    f.emu.usb_raw = true;
    println!("booted, stack {:08x}; USB start, mode {mode}: {:?}", sp + 0x400, f.call(INIT, &[mode], 5_000_000));
    println!("bus reset: {:?}", f.call(RESET, &[], 1_000_000));
    println!("set address: {:?}", f.control([0, 5, 9, 0, 0, 0, 0, 0], &[]));
    println!("set configuration: {:?}", f.control([0, 9, 1, 0, 0, 0, 0, 0], &[]));
    f.snapshot = (f.emu.ddr().to_vec(), f.emu.mem(0, 0x10000).unwrap().to_vec());
    f.stores.clear();
    f.loads.clear();
    f.pcs.clear();
    f
}

/// A mass-storage command block on endpoint 1, in the given USB mode.
fn cbw(mode: u32, cdb: &[u8]) {
    let mut f = boot(mode);
    let mut b = [0u8; 31];
    b[..4].copy_from_slice(b"USBC");
    b[4..8].copy_from_slice(&[1, 2, 3, 4]);
    b[14] = cdb.len() as u8;
    b[15..15 + cdb.len()].copy_from_slice(cdb);
    f.emu.mem_mut(EP1_OUT, 31).unwrap().copy_from_slice(&b);
    f.emu.spr_poke(0xa058, 1); // packet received
    f.emu.spr_poke(0xa060, 31);
    f.emu.spr_poke(0xa064, 0);
    f.label = format!("CBW {cdb:02x?}");
    f.stop_at = Some(0x0204_1674); // the shutdown before the BootROM loader; it waits on interrupts, so the call stops there
    let end = f.call(POLL, &[], 5_000_000);
    println!("mode {mode}, command block {cdb:02x?}: {}", if f.emu.pc == 0x0204_1674 { "reaches the loader hand-over 0x02041674".into() } else { format!("{end:x?}") });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(100_000u64);
    match args.first().map(String::as_str) {
        Some("cbw") => {
            for mode in [0, 1] {
                cbw(mode, &[0xda]);
                cbw(mode, &[0xcd, 0x78, 0x56, 0x34, 0x12]);
            }
        }
        Some("control") => {
            let mut f = boot(1);
            let mut rng = Rng(args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1u64) * 0x9e37_79b9_7f4a_7c15);
            let (mut ends, mut odd) = (BTreeMap::<String, u64>::new(), 0);
            let mut nulls = BTreeMap::<u16, u32>::new();
            let mut longest = (0, String::new());
            for i in 0..n(1) {
                let ty = if rng.next() % 4 == 0 { rng.next() } else { rng.pick(&[0x00, 0x01, 0x02, 0x80, 0x81, 0x82, 0x21, 0xa1, 0x22, 0xa2, 0x40, 0xc0]) } as u8;
                let rq = if rng.next() % 4 == 0 { rng.next() } else { rng.pick(&[0, 1, 3, 5, 6, 7, 8, 9, 10, 11, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0xfe, 0xff]) } as u8;
                let val = if rng.next() % 3 == 0 { rng.next() } else { rng.pick(&[0, 1, 2, 3, 5, 0x100, 0x200, 0x300, 0x301, 0x302, 0x303, 0x304, 0x305, 0x400, 0x600, 0x700, 0x1300, 0x1400, 0xff00]) } as u16;
                let ind = if rng.next() % 3 == 0 { rng.next() } else { rng.pick(&[0, 1, 2, 3, 0x81, 0x82, 0x83, 0x84, 0x200, 0x300, 0x400, 0x500, 0x502, 0x409, 0xffff]) } as u16;
                let len = if rng.next() % 3 == 0 { rng.next() } else { rng.pick(&[0, 1, 2, 3, 4, 8, 18, 26, 34, 64, 255, 1024, 0xffff]) } as u16;
                let (v, x, l) = (val.to_le_bytes(), ind.to_le_bytes(), len.to_le_bytes());
                let setup = [ty, rq, v[0], v[1], x[0], x[1], l[0], l[1]];
                let data: Vec<u8> = (0..64).map(|_| if rng.next() % 4 == 0 { rng.pick(&[0, 1, 0x7f, 0x80, 0xff]) as u8 } else { rng.next() as u8 }).collect();
                let (end, sent) = f.control(setup, &data);
                if sent > longest.0 {
                    longest = (sent, f.label.clone());
                }
                let key = match end {
                    End::Returned(_) => "returned".to_string(),
                    e => format!("{e:x?} at {:08x}", f.emu.pc),
                };
                if key.starts_with("WildJump(0)") {
                    *nulls.entry(ind).or_default() += 1u32;
                } else if key != "returned" {
                    if odd < 20 {
                        println!("#{i} {key}: {}", f.label);
                    }
                    odd += 1;
                    f.restore();
                }
                *ends.entry(key).or_default() += 1;
            }
            println!("endings {ends:?}; longest reply {} bytes for {}", longest.0, longest.1);
            println!("jumps to address 0, by wIndex: {nulls:x?}");
            f.report();
        }
        Some("stream") => {
            // sessions: odd webcam and microphone settings, streams on and off, the firmware running with its interrupts in between
            let mut f = boot(1);
            let mut rng = Rng(args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1u64) * 0x9e37_79b9_7f4a_7c15);
            let (mut faults, mut ends) = (0, BTreeMap::<String, u32>::new());
            for session in 0..n(1) {
                let mut story = String::new();
                for _ in 0..rng.next() % 12 + 1 {
                    let mut data: Vec<u8> = (0..64).map(|_| rng.next() as u8).collect();
                    if rng.next() % 2 == 0 {
                        data[2] = 1; // plausible format and frame numbers, so that the rest is used
                        data[3] = (rng.next() % 5) as u8;
                    }
                    let setup: [u8; 8] = match rng.next() % 6 {
                        0 | 1 => [0x21, 1, 0, (rng.next() % 5) as u8, 1, 0, 26, 0], // video probe, commit, still
                        2 => [0x01, 11, (rng.next() % 4) as u8, 0, 1, 0, 0, 0],     // video stream on, off
                        3 => [0x01, 11, (rng.next() % 6) as u8, 0, 3, 0, 0, 0],     // microphone on, off
                        4 => [0x22, 1, 0, 1, 0x83, 0, 3, 0],                        // microphone rate
                        _ => [0x21, 1, 0, rng.next() as u8, 0, (rng.next() % 6 + if rng.next() % 2 == 0 { 3 } else { 0 }) as u8 & 3 | 4, 8, 0],
                    };
                    if setup[4] == 0 && setup[5] == 5 {
                        continue; // the uninstalled handler, known
                    }
                    // calls borrow the CPU between two instructions that do not depend on the compare flag
                    while matches!(f.emu.peek32(f.emu.pc) >> 26, 3 | 4) {
                        f.emu.run(f.emu.cycles + 1);
                    }
                    let (regs, pc) = (f.emu.r, f.emu.pc);
                    f.sp = regs[1] - 0x400;
                    let (end, _) = f.control(setup, &data);
                    story += &format!("{} -> {end:x?}; ", f.label);
                    if matches!(end, End::Returned(_)) {
                        let end = f.call(POLL, &[], 3_000_000);
                        *ends.entry(match end { End::Returned(_) => "returned".into(), e => format!("video poll {e:x?} at {:08x}", f.emu.pc) }).or_default() += 1;
                    } else {
                        *ends.entry(format!("{end:x?} at {:08x}", f.emu.pc)).or_default() += 1;
                    }
                    f.emu.r = regs;
                    f.emu.pc = pc;
                    let mut bad = f.emu.stop_reason != 0;
                    for _ in 0..rng.next() % 30 {
                        f.emu.step_slice();
                        // the firmware's fault handler (SRAM 0x1c2c) only waits for the watchdog
                        bad |= f.emu.stop_reason != 0 || (0x1c2c..0x1c80).contains(&f.emu.pc);
                    }
                    if bad {
                        break;
                    }
                }
                if f.emu.stop_reason != 0 || (0x1c2c..0x1c80).contains(&f.emu.pc) {
                    faults += 1;
                    if faults <= 5 {
                        println!("session {session}: fault, pc {:08x}, stop {}: {story}", f.emu.pc, f.emu.stop_reason);
                    }
                    f = boot(1);
                }
            }
            println!("faults: {faults}; calls: {ends:?}");
            f.report();
        }
        Some("jpeg") => {
            // the picture header parser 0x0203c4dc with a Huffman table whose 16 code counts are all `count`; its buffer is 1024 bytes
            for count in [1u8, 10, 40, 255] {
                let mut f = boot(1);
                let mut j = vec![0xff, 0xd8, 0xff, 0xc4, 0, 0, 0x11];
                j.extend([count; 16]);
                j.extend(vec![0x41u8; count as usize * 16]);
                let l = (j.len() - 4) as u16;
                j[4..6].copy_from_slice(&l.to_be_bytes());
                j.extend([0xff, 0xda, 0, 12, 1]);
                j.extend([0u8; 64]);
                let at = f.sp - 0x8000;
                f.emu.mem_mut(at, j.len() as u32).unwrap().copy_from_slice(&j);
                let end = f.call(0x0203_c4dc, &[at], 3_000_000);
                let buffer = f.emu.peek32(0x0208_2b6c + 48);
                let last = f.stores.values().map(|e| e.1).filter(|a| (buffer..buffer + 0x2000).contains(a)).max().unwrap_or(0);
                println!("{} symbols: {end:x?}; buffer {buffer:08x}, last byte written at offset {} of 1024", count as u32 * 16, last.wrapping_sub(buffer));
            }
        }
        Some("null") => {
            // where a jump to address 0 leads: runs on, printing the first jumps, then the state after a while
            let mut f = boot(1);
            for a in (0..0x20).step_by(4) {
                print!("{:08x} ", f.emu.peek32(a));
            }
            println!("at address 0");
            println!("{:x?}", f.control([0x21, 1, 0, 0, 0, 5, 0, 0], &[]));
            f.emu.usb_raw = false;
            let (mut last, mut shown) = (0u32, 0);
            for _ in 0..3_000_000u32 {
                let pc = f.emu.pc;
                if pc.wrapping_sub(last) != 4 && shown < 25 {
                    print!("{pc:x} ");
                    shown += 1;
                }
                last = pc;
                f.emu.run(f.emu.cycles + 1);
                if f.emu.stop_reason != 0 {
                    break;
                }
            }
            println!("\nthen pc {:08x}, stop reason {}", f.emu.pc, f.emu.stop_reason);
        }
        _ => eprintln!("vpc-usbfuzz jpeg | null | cbw | control N [SEED] | stream N [SEED]"),
    }
}
