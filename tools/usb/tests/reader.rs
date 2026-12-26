//! The flash reader, run in the emulator against the dump of the camera's flash.
use vpc_core::{Emu, Host, STOP_RETURN};
use vpc_usb::reader;

struct Quiet;
impl Host for Quiet {
    fn log(&mut self, _: u64, _: u32, _: std::fmt::Arguments) {}
    fn uart_line(&mut self, _: u64, _: &[u8]) {}
    fn audio(&mut self, _: &[i16], _: u32) {}
}

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
const ENTRY: u32 = 0x2000;
const REQUEST: u32 = 0x3400;

fn request(emu: &mut Emu<Quiet>, words: [u32; 7]) -> u32 {
    let block: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    emu.mem_mut(REQUEST, 28).unwrap().copy_from_slice(&block);
    emu.enter(ENTRY, REQUEST);
    for register in [14, 16, 18, 20] {
        emu.r[register] = 0x1000 + register as u32;
    }
    let stack = emu.r[1];
    for _ in 0..1000 {
        if emu.stop_reason != 0 {
            break;
        }
        emu.step_slice();
    }
    assert_eq!(emu.stop_reason, STOP_RETURN, "the reader did not return to the loader");
    assert_eq!(emu.r[1], stack);
    for register in [14, 16, 18, 20] {
        assert_eq!(emu.r[register], 0x1000 + register as u32, "r{register} was not given back");
    }
    emu.peek32(REQUEST + 20)
}

#[test]
fn identifies_and_reads() {
    let flash = std::fs::read(format!("{ROOT}dumps/stock-flash.bin")).unwrap();
    let mut emu = Emu::new(Quiet);
    emu.load_rom(vpc_usb::cam::ROM, &std::fs::read(format!("{ROOT}re/bootrom-hidden/bootrom-hidden.bin")).unwrap());
    emu.load_flash(&flash);
    let code = reader::build(ENTRY);
    assert!(ENTRY as usize + code.len() < REQUEST as usize - 0x200, "the code reaches the request's save area or stack");
    emu.mem_mut(ENTRY, code.len() as u32).unwrap().copy_from_slice(&code);
    assert_eq!(request(&mut emu, [reader::MAGIC, 1, 0, 0, 3, 1, 0]), 0);
    assert_eq!(emu.mem(REQUEST + 28, 3).unwrap(), [0x5e, 0x40, 0x15]);
    for (address, length) in [(0usize, 480usize), (0x7e600, 480), (0x1ffff0, 16), (0x12345, 7)] {
        assert_eq!(request(&mut emu, [reader::MAGIC, 1, 1, address as u32, length as u32, 1, 0]), 0);
        assert_eq!(emu.mem(REQUEST + 28, length as u32).unwrap(), &flash[address..address + length]);
    }
    // Not a request, and requests this reader does not have: nothing happens.
    for words in [[0, 1, 1, 0, 4, 1, 0], [reader::MAGIC, 1, 2, 0, 4, 1, 0], [reader::MAGIC, 1, 3, 0, 4, 1, 0]] {
        assert_eq!(request(&mut emu, words), 1);
    }
    assert_eq!(emu.flash_image().unwrap(), (&flash[..], false));
}

/// What the code can send to the flash chip: the constants it puts in r3 before an exchange.
#[test]
fn sends_only_reads() {
    let code = reader::build(ENTRY);
    let words = code.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
    let mut sent: Vec<u32> = words.filter(|w| w >> 16 == 0x27 << 10 | 3 << 5).map(|w| w & 0xffff).collect();
    sent.sort();
    sent.dedup();
    assert_eq!(sent, [0x03, 0x9f, 0xff]);
}
