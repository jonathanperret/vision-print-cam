//! What a peripheral needs before it works (wiring.rs), the PSRAM's start, the DMA copy channels, the CPU's odd cases and the other points raised
//! by programs written from the hardware reference alone (hardware-reference-feedback.md, 2026-12-26).
extern crate std;
use crate::lab::LabOptions;
use crate::*;
use std::string::{String, ToString};
use std::vec::Vec;

/// Keeps the log, the UART's lines and the sound.
#[derive(Default)]
struct Heard {
    log: Vec<String>,
    uart: Vec<String>,
    sound: Vec<i16>,
}
impl Host for Heard {
    fn log(&mut self, _: u64, _: u32, message: fmt::Arguments) {
        self.log.push(message.to_string());
    }
    fn uart_line(&mut self, _: u64, line: &[u8]) {
        self.uart.push(String::from_utf8_lossy(line).into_owned());
    }
    fn audio(&mut self, samples: &[i16], _: u32) {
        self.sound.extend(samples);
    }
}
fn file(name: &str) -> Vec<u8> {
    let path = std::format!("{}/../../{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}
/// A camera after a launch into RAM, running nothing.
fn launched() -> Emu<Heard> {
    Emu::new(Heard::default())
}
fn said(e: &Emu<Heard>, what: &str) -> bool {
    e.host.log.iter().any(|l| l.contains(what))
}
fn pass(e: &mut Emu<Heard>, seconds: f64) {
    e.cycles += (seconds * e.cpu_hz as f64) as u64;
    e.service();
}
// The few instructions the programs below are made of.
const fn ori(d: u32, a: u32, k: u32) -> u32 {
    0xa800_0000 | d << 21 | a << 16 | k
}
const fn movhi(d: u32, k: u32) -> u32 {
    0x1800_0000 | d << 21 | k
}
const fn mfspr(d: u32, a: u32, k: u32) -> u32 {
    0xb400_0000 | d << 21 | a << 16 | k
}
const fn lwz(d: u32, a: u32, i: u32) -> u32 {
    0x8400_0000 | d << 21 | a << 16 | i
}
const fn sw(a: u32, b: u32, i: u32) -> u32 {
    0xd400_0000 | (i >> 11) << 21 | a << 16 | b << 11 | i & 0x7ff
}
const fn op(d: u32, a: u32, b: u32, low: u32) -> u32 {
    0xe000_0000 | d << 21 | a << 16 | b << 11 | low
}
const ADD: u32 = 0;
const SUB: u32 = 2;
const MUL: u32 = 0x306;
const DIV: u32 = 0x309;
const fn jr(b: u32) -> u32 {
    0x4400_0000 | b << 11
}
const HERE: u32 = 0; // l.j to itself
/// Runs these instructions in RAM for a millisecond.
fn program(code: &[u32]) -> Emu<Heard> {
    let mut e = launched();
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
    e.mem_mut(DDR_BASE, bytes.len() as u32).unwrap().copy_from_slice(&bytes);
    e.enter(DDR_BASE, 0);
    e.step_slice();
    e
}

// ---- the DMA copy channels

#[test]
fn a_dma_copy_channel_copies_as_the_reference_says() {
    for base in [0x8900, 0x8910, 0x8920] {
        let mut e = launched();
        e.mem_mut(DDR_BASE + 0x1000, 8).unwrap().copy_from_slice(b"12345678");
        e.spr_write(base, 8);
        e.spr_write(base, 1);
        e.spr_write(base + 4, DDR_BASE + 0x1000);
        e.spr_write(base + 8, DDR_BASE + 0x2000);
        assert_eq!(e.spr_read(base) & 2, 0);
        e.spr_write(base + 0xc, 7);
        assert_eq!((e.spr_read(base) & 2, e.mem(DDR_BASE + 0x2000, 8).unwrap()), (2, &b"12345678"[..]));
        e.spr_write(base, 8);
        assert_eq!(e.spr_read(base) & 2, 0);
    }
}
#[test]
fn a_copy_from_the_bootrom_never_ends() {
    let mut e = launched();
    e.mem_mut(DDR_BASE + 0x2000, 4).unwrap().copy_from_slice(b"kept");
    for (register, value) in [(0x8900, 8), (0x8900, 1), (0x8904, ROM_BASE + 0x400), (0x8908, DDR_BASE + 0x2000), (0x890c, 3)] {
        e.spr_write(register, value);
    }
    assert_eq!((e.spr_read(0x8900) & 2, e.mem(DDR_BASE + 0x2000, 4).unwrap()), (0, &b"kept"[..]));
}
#[test]
fn a_dma_copy_channel_that_is_off_copies_nothing() {
    let mut e = launched();
    e.mem_mut(DDR_BASE + 0x2000, 4).unwrap().copy_from_slice(b"kept");
    for (register, value) in [(0x8900, 8), (0x8904, DDR_BASE + 0x1000), (0x8908, DDR_BASE + 0x2000), (0x890c, 3)] {
        e.spr_write(register, value);
    }
    assert_eq!((e.spr_read(0x8900) & 2, e.mem(DDR_BASE + 0x2000, 4).unwrap()), (0, &b"kept"[..]));
    assert!(said(&e, "while the channel is off"));
}

// ---- the UART

fn send(e: &mut Emu<Heard>, text: &str) {
    for byte in text.bytes() {
        e.spr_write(0x9088, byte as u32);
    }
}
#[test]
fn uart_text_with_no_pin_is_shown_and_said_to_have_none() {
    // as our programs set it: the output's pin mux at 0
    let mut e = launched();
    e.spr_write(0x8340, 0);
    send(&mut e, "hello\n");
    assert_eq!(e.host.uart, ["hello"]);
    assert!(said(&e, "the UART sends with its output on no pin"));
}
#[test]
fn uart_text_with_no_pin_can_be_hidden() {
    let mut e = launched();
    e.uart_pin_only = true;
    send(&mut e, "hidden\n");
    assert!(e.host.uart.is_empty());
    // PA7: pin mux 2 = 6, and the pin the UART's
    e.spr_write(0x8340, 6 << 5);
    e.spr_write(0x8100, e.spr_peek(0x8100) | 0x80);
    send(&mut e, "seen\n");
    assert_eq!(e.host.uart, ["seen"]);
}
#[test]
fn the_uart_sends_nothing_while_off() {
    let mut e = launched();
    e.spr_write(0x9080, 0);
    send(&mut e, "lost\n");
    e.spr_write(0x9080, 0x10);
    send(&mut e, "sent\n");
    assert_eq!(e.host.uart, ["sent"]);
    assert!(said(&e, "while it is off"));
}
#[test]
fn the_stock_boot_has_its_text_on_pa7() {
    let mut e = launched();
    e.uart_pin_only = true;
    e.load_flash(&file("dumps/stock-flash.bin"));
    e.stock_reset();
    for _ in 0..300 {
        e.step_slice();
    }
    assert!(e.host.uart.iter().any(|l| l == "pass"), "{:?}", e.host.uart);
    assert!(!said(&e, "on no pin"));
}

// ---- clocks and pins

/// The flash chip's identity, by the port's registers: select, send 9f, read three bytes.
fn flash_id(e: &mut Emu<Heard>) -> Option<[u32; 3]> {
    e.spr_write(0x9000, 0x0111_5005 & !0x4000);
    let byte = |e: &mut Emu<Heard>, out: u32, read: bool| {
        e.spr_write(0x9000, e.spr_peek(0x9000) & !0x80 | if read { 0x80 } else { 0 });
        e.spr_write(0x9248, 0);
        e.spr_write(0x9250, out);
        e.spr_write(0x9244, 0x03ff_0001);
        (e.spr_read(0x9248) & 1 != 0).then(|| e.spr_read(0x9250))
    };
    byte(e, 0x9f, false)?;
    let id = [byte(e, 0xff, true)?, byte(e, 0xff, true)?, byte(e, 0xff, true)?];
    e.spr_write(0x9000, 0x0111_5005);
    Some(id)
}
#[test]
fn the_flash_answers_when_clocked_and_routed() {
    let mut e = launched();
    assert_eq!(flash_id(&mut e), Some([0x5e, 0x40, 0x15]));
    // its clock stopped, by either clock gate: no transfer ends
    for (register, bit) in [(0x8840, 1 << 20), (0x8844, 1 << 3)] {
        let mut e = launched();
        e.spr_write(register, e.spr_peek(register as u16) | bit);
        assert_eq!(flash_id(&mut e), None);
        assert!(said(&e, "the flash SPI is used with its clock stopped"));
    }
    // its pins not routed, or not the peripheral's: transfers end, and read ff
    for (register, value) in [(0x8344, 0x0001_0000), (0x8100, 0x507)] {
        let mut e = launched();
        e.spr_write(register, value);
        assert_eq!(flash_id(&mut e), Some([0xff; 3]));
        assert!(said(&e, "the flash is used, but its pins"));
    }
}
#[test]
fn the_bootrom_reads_the_flash_with_the_clock_gates_as_at_power_on() {
    // the ROM never opens clock gate 20 nor bit 3 of 0x8844: closed at power-on, nothing starts from the flash
    let mut e = launched();
    e.load_flash(&file("dumps/stock-flash.bin"));
    e.set_lab(LabOptions { spr: std::vec![(0x8840, 1 << 20)], ..Default::default() });
    e.stock_reset();
    for _ in 0..300 {
        e.step_slice();
    }
    assert!(!e.host.uart.iter().any(|l| l == "pass"));
}
#[test]
fn the_pmic_needs_its_bus_clocked() {
    let read = |e: &mut Emu<Heard>| {
        e.spr_write(0x88e0, e.spr_peek(0x88e0) | 0x100);
        e.spr_write(0x88ec, 0x54);
        e.spr_write(0x88ec, 0);
        e.spr_read(0x88ec)
    };
    let mut e = launched();
    assert_eq!(read(&mut e), 0x21);
    let mut e = launched();
    e.spr_write(0x8840, e.spr_peek(0x8840) | 1 << 17);
    assert_eq!(read(&mut e), 0);
    assert!(said(&e, "the bus to the PMIC is used with its clock stopped"));
}
#[test]
fn the_adc_converts_only_with_its_clock() {
    let convert = |e: &mut Emu<Heard>| {
        e.spr_write(0x9170, 0x13);
        e.spr_write(0x9170, 0x93);
        e.cycles += 144_000;
        (e.spr_read(0x9170) & 0x40, e.spr_read(0x9178))
    };
    let mut e = launched();
    assert_eq!(convert(&mut e), (0, ADC_IDLE));
    let mut e = launched();
    e.spr_write(0x8840, e.spr_peek(0x8840) | 1 << 29);
    assert_eq!(convert(&mut e), (0, 0));
    assert!(said(&e, "the ADC is used with its clock stopped"));
}
#[test]
fn the_panel_gets_bytes_only_through_routed_pins() {
    let commands = |e: &mut Emu<Heard>| {
        e.panel_hw_reset();
        for command in [0x11, 0x35] {
            e.spr_write(0x8010, e.spr_peek(0x8010) & !4);
            e.spr_write(0xa858, command);
        }
        e.te_on()
    };
    let mut e = launched();
    assert!(commands(&mut e));
    // pin mux 16 not the screen's; a data pin not the controller's; the controller's clock stopped
    for (register, value, what) in [(0x8348, 0x803, "the screen is used, but its pins"), (0x8108, 0xffdf, "the screen is used, but its pins"), (0x8840, 0x0200_8000, "the screen controller is used with its clock stopped")] {
        let mut e = launched();
        e.spr_write(register, value);
        assert!(!commands(&mut e), "{register:x}");
        assert!(said(&e, what), "{:?}", e.host.log);
    }
}
#[test]
fn a_panel_switched_on_without_its_makers_set_up_is_reported() {
    let mut e = launched();
    e.panel_hw_reset();
    e.spr_write(0x8010, e.spr_peek(0x8010) & !4);
    for command in [0x11, 0x29] {
        e.spr_write(0xa858, command);
    }
    assert!(said(&e, "none of the maker's set-up commands"));
    let mut e = launched();
    e.panel_hw_reset();
    e.spr_write(0x8010, e.spr_peek(0x8010) & !4);
    for command in [0xfd, 0x11, 0x29] {
        e.spr_write(0xa858, command);
    }
    assert!(!said(&e, "none of the maker's set-up commands"));
}
/// A card of 4 MiB, empty: does it answer CMD8?
fn card_answers(change: Option<(u32, u32)>) -> (bool, Emu<Heard>) {
    let mut e = launched();
    e.set_lab(LabOptions { sd_image: Some(std::vec![0; 4 << 20]), ..Default::default() });
    if let Some((register, value)) = change {
        e.spr_write(register, value);
    }
    e.spr_write(0x9880, 1);
    e.spr_write(0x9898, 8);
    e.spr_write(0x989c, 0x1aa);
    e.spr_write(0x9884, 1);
    e.cycles += 144_000;
    let status = e.spr_read(0x9880);
    (status & 1 << 19 == 0 && status & 1 << 17 != 0, e)
}
#[test]
fn the_card_answers_when_clocked_and_routed() {
    assert!(card_answers(None).0);
    let (answers, e) = card_answers(Some((0x8840, 0x0040_8000)));
    assert!(!answers && said(&e, "the SD card controller is used with its clock stopped"));
    let (answers, e) = card_answers(Some((0x8344, 0x0010_0000)));
    assert!(!answers && said(&e, "the SD card is used, but its pins"));
    let (answers, e) = card_answers(Some((0x8100, 0xd00)));
    assert!(!answers && said(&e, "the SD card is used, but its pins"));
}
/// One command to the card as the reference's "A command" has it; the short reply.
fn card_command(e: &mut Emu<Heard>, number: u32, argument: u32, kind: u32) -> u32 {
    e.spr_write(0x9898, number + 0x40);
    e.spr_write(0x989c, argument);
    e.spr_write(0x9884, 1 << 17);
    e.spr_write(0x988c, 0x2000);
    e.spr_write(0x9884, kind);
    e.cycles += 1000;
    assert_ne!(e.spr_read(0x9880) & 1 << 17, 0, "command {number}");
    let reply = e.spr_read(0x989c);
    e.spr_write(0x9884, 1 << 17);
    reply
}
#[test]
fn a_sector_goes_to_the_card_when_bit_5_of_the_events_says_send() {
    let mut e = launched();
    e.set_lab(LabOptions { sd_image: Some(std::vec![0; 4 << 20]), ..Default::default() });
    for (register, value) in [(0x9880, 0), (0x9880, 0x42), (0x9888, 239), (0x9884, 0), (0x9880, 0x43)] {
        e.spr_write(register, value);
    }
    card_command(&mut e, 0, 0, 2);
    card_command(&mut e, 8, 0x1aa, 1);
    card_command(&mut e, 55, 0, 1);
    assert_ne!(card_command(&mut e, 41, 0x40ff_8000, 1) >> 31, 0);
    card_command(&mut e, 2, 0, 3);
    let address = card_command(&mut e, 3, 0, 1) & 0xffff_0000;
    card_command(&mut e, 7, address, 5);
    let from = DDR_BASE + 0x1000;
    e.mem_mut(from, 512).unwrap().fill(0x5a);
    // the command, then the DMA with bits 4 and 5: the sector is sent, and bits 22:21 read 2
    card_command(&mut e, 24, 7, 1);
    e.spr_write(0x9890, from);
    e.spr_write(0x9884, 1 << 15);
    e.spr_write(0x9894, 512);
    e.spr_write(0x9884, e.spr_peek(0x9884) | 0x30);
    e.cycles += 144_000;
    assert_eq!(e.spr_read(0x9880) & (1 << 15 | 3 << 21 | 1 << 16), 1 << 15 | 2 << 21);
    e.spr_write(0x9884, 1 << 15);
    let (image, written) = e.sd_image().unwrap();
    assert!(written && image[7 * 512..8 * 512].iter().all(|&b| b == 0x5a) && image[8 * 512] == 0);
    // with bit 4 alone the controller waits for data from the card, and nothing is sent: no end
    card_command(&mut e, 24, 9, 1);
    e.spr_write(0x9890, from);
    e.spr_write(0x9884, 1 << 15);
    e.spr_write(0x9894, 512);
    e.spr_write(0x9884, e.spr_peek(0x9884) | 0x10);
    e.spr_write(0x9880, e.spr_peek(0x9880) | 2);
    e.cycles += 144_000;
    assert_eq!(e.spr_read(0x9880) & 1 << 15, 0);
    assert!(e.sd_image().unwrap().0[9 * 512..10 * 512].iter().all(|&b| b == 0));
}
#[test]
fn the_rotation_engine_and_the_run_length_encoder_need_their_clocks() {
    let mut e = launched();
    e.spr_write(0x8844, 1 << 2 | 1 << 1);
    for (register, value) in [(0x89a0, 15 << 16 | 15), (0x8990, DDR_BASE + 0x1000), (0x8994, DDR_BASE + 0x2000), (0x8998, DDR_BASE + 0x3000), (0x899c, DDR_BASE + 0x4000), (0x89a4, 8 << 16 | 8), (0x898c, 0x8000_0001)] {
        e.spr_write(register, value);
    }
    for (register, value) in [(0xd000, DDR_BASE + 0x1000), (0xd004, 4), (0xd008, DDR_BASE + 0x5000), (0xd010, 4), (0xd018, 3)] {
        e.spr_write(register, value);
    }
    e.cycles += 14_400_000;
    assert_eq!((e.spr_read(0x89a8) & 1, e.spr_read(0xd014) & 3), (0, 0));
    assert!(said(&e, "the rotation engine is used with its clock stopped") && said(&e, "the run-length encoder is used with its clock stopped"));
}

// ---- the PSRAM

#[test]
fn the_psram_does_not_answer_until_it_is_started() {
    let mut e = launched();
    e.stock_reset();
    assert_eq!((e.spr_read(0xf860), e.mem(DDR_BASE, 4)), (0, None));
    // from the on-chip RAM: store to the PSRAM, load it back, then go there
    let code = [movhi(3, 0x0200), ori(4, 0, 0x1234), sw(3, 4, 0), lwz(5, 3, 0), jr(3)];
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
    e.mem_mut(0x1000, bytes.len() as u32).unwrap().copy_from_slice(&bytes);
    e.pc = 0x1000;
    e.step_slice();
    assert_eq!((e.r[5], e.stop_reason, &e.ddr()[..4]), (0, STOP_NO_RAM, &[0u8; 4][..]));
    assert!(said(&e, "the PSRAM is used") && said(&e, "which nothing has started"));
    // the controller, held in reset, does not start; let go, it does
    e.spr_write(0xf800, 1);
    assert_eq!(e.spr_read(0xf860), 0);
    e.spr_write(0x8884, 1);
    e.spr_write(0xf800, 1);
    assert_eq!((e.spr_read(0xf860), e.mem(DDR_BASE, 4).is_some()), (3, true));
    // the step that looks at the chip's delays was left out: it starts, and the log says so; not when 0xf818 was read
    assert!(said(&e, "without its delays having been looked at"));
    e.stock_reset();
    e.host.log.clear();
    e.spr_write(0x8884, 1);
    e.spr_read(0xf818);
    e.spr_write(0xf800, 1);
    assert!(e.spr_read(0xf860) == 3 && !said(&e, "without its delays"));
}
#[test]
fn the_stock_bootstrap_starts_the_psram_and_a_launch_inherits_it() {
    let mut e = launched();
    assert!(e.mem(DDR_BASE, 4).is_some());
    e.load_flash(&file("dumps/stock-flash.bin"));
    e.stock_reset();
    assert!(e.mem(DDR_BASE, 4).is_none());
    for _ in 0..300 {
        e.step_slice();
    }
    assert!(e.mem(DDR_BASE, 4).is_some() && said(&e, "the PSRAM is started") && e.stop_reason == RUNNING);
}

// ---- sound

/// Plays 160 samples of 1000 and gives what was heard of them.
fn played(set_up: impl Fn(&mut Emu<Heard>)) -> (bool, Emu<Heard>) {
    let mut e = launched();
    set_up(&mut e);
    let samples: Vec<u8> = (0..160).flat_map(|_| 1000i16.to_le_bytes()).collect();
    e.mem_mut(DDR_BASE + 0x1000, 320).unwrap().copy_from_slice(&samples);
    pass(&mut e, 0.001);
    e.host.sound.clear();
    e.spr_write(0x915c, 0x4000_0000 | 4 << 4); // 16 kHz at 96 MHz
    e.spr_write(0x9148, DDR_BASE + 0x1000);
    e.spr_write(0x9158, 160);
    e.spr_write(0x914c, 8);
    pass(&mut e, 0.02);
    (e.host.sound.contains(&1000), e)
}
#[test]
fn sound_needs_the_filter_the_amplifier_and_the_clock() {
    assert!(played(|e| e.spr_write(0x8874, 0x2bb)).0);
    let (heard, e) = played(|_| {});
    assert!(!heard && said(&e, "the amplifier off"));
    let (heard, e) = played(|e| {
        e.spr_write(0x8874, 0x2bb);
        for i in 0..27 {
            e.spr_write(0x915c, 0x4f80_0000 | i << 18); // the coefficients, all 0
        }
    });
    assert!(!heard && said(&e, "the filter's coefficients all 0"));
    let (heard, e) = played(|e| {
        e.spr_write(0x8874, 0x2bb);
        e.spr_write(0x8840, 0x0100_8000);
    });
    assert!(!heard && said(&e, "the codec is used with its clock stopped"));
}
#[test]
fn a_start_from_the_flash_has_no_filter_and_a_launch_has_the_stock_one() {
    let mut e = launched();
    assert_eq!(e.filter, STOCK_FILTER.map(|c| c as u32));
    e.spr_write(0x915c, 0x4f80_0000 | 26 << 18 | 0x1234);
    assert_eq!(e.filter[26], 0x1234);
    e.stock_reset();
    assert_eq!(e.filter, [0; 27]);
}
#[test]
fn the_microphone_records_only_with_its_clock() {
    let record = |clock_gates: u32| {
        let mut e = launched();
        e.spr_write(0x8840, clock_gates);
        e.mem_mut(DDR_BASE + 0x1000, 64).unwrap().fill(0);
        for (register, value) in [(0x9100, 0x0017_4000), (0x9108, DDR_BASE + 0x1000), (0x910c, 15), (0x9100, 0x0017_4004), (0x9100, 0x0017_400c), (0x9114, 0x8000_0000)] {
            e.spr_write(register, value);
        }
        let ready = e.spr_read(0x9114) & 4 != 0;
        e.spr_write(0x9100, 0x0017_400d);
        pass(&mut e, 0.01);
        (ready, e.spr_read(0x9114) & 1 != 0, e.mem(DDR_BASE + 0x1000, 64).unwrap().iter().any(|&b| b != 0))
    };
    // bit 2 of 0x9114 says "ready", not "full": the block is full, and written, only once the recording runs (bit 0 of 0x9100)
    assert_eq!(record(0x8000), (true, true, true));
    assert_eq!(record(0x0100_8000), (true, false, false));
}

// ---- the state a start in RAM finds

#[test]
fn every_start_in_ram_finds_the_clock_set_and_the_calibration_word() {
    let mut e = launched();
    assert_eq!(e.rtc, 0);
    launch::stock_leaves(&mut e);
    assert_eq!((e.mem(0x1fec, 4).unwrap(), e.rtc), (&804u32.to_le_bytes()[..], 851_428_800));
    assert_eq!(e.mem(0x4fa4, 12).unwrap(), [0xf1, 0x51, 0x06, 0x5e, 0x43, 0, 0, 0, 0, 0, 0, 0xce]);
}

// ---- the CPU and the memory

#[test]
fn the_overflow_bit_is_bit_11_of_spr_18() {
    let flags = |a: u32, b: u32, what: u32| {
        let e = program(&[movhi(3, a >> 16), ori(3, 3, a & 0xffff), movhi(4, b >> 16), ori(4, 4, b & 0xffff), op(5, 3, 4, what), mfspr(6, 0, 0x18), HERE]);
        (e.r[5], e.r[6] & 0x800 != 0)
    };
    assert_eq!(flags(0x7fff_ffff, 1, ADD), (0x8000_0000, true));
    assert_eq!(flags(0xffff_ffff, 1, ADD), (0, false));
    assert_eq!(flags(0x8000_0000, 1, SUB), (0x7fff_ffff, true));
    assert_eq!(flags(5, 7, SUB), (0xffff_fffe, false));
    assert_eq!(flags(0x0001_0000, 0x0001_0000, MUL), (0, true));
    assert_eq!(flags(0xffff_ffff, 3, MUL), (0xffff_fffd, false));
    assert_eq!(flags(7, 0, DIV), (0, true));
    assert_eq!(flags(7, 2, DIV), (3, false));
}
#[test]
fn the_cpu_stops_on_a_load_from_nowhere_and_an_unaligned_jump() {
    // the load the camera was given: 0x7ffffff0
    let e = program(&[movhi(3, 0x7fff), ori(3, 3, 0xfff0), lwz(4, 3, 0), ori(5, 0, 1), HERE]);
    assert_eq!((e.stop_reason, e.r[5]), (STOP_CPU, 0));
    assert!(said(&e, "load from nowhere"));
    let e = program(&[movhi(3, 0x0200), ori(3, 3, 0x0102), jr(3), HERE]);
    assert_eq!(e.stop_reason, STOP_CPU);
    assert!(said(&e, "jump to an unaligned address"));
}
#[test]
fn the_on_chip_ram_ends_at_4fff() {
    let e = program(&[ori(3, 0, 0x4ffc), ori(4, 0, 0x1234), sw(3, 4, 0), sw(3, 4, 4), lwz(5, 3, 0), lwz(6, 3, 4), HERE]);
    assert_eq!((e.r[5], e.r[6], e.stop_reason), (0x1234, 0, RUNNING));
    assert!(said(&e, "above the on-chip RAM"));
    // the USB controller's packets are memory
    let e = program(&[ori(3, 0, 0x8000), ori(4, 0, 0x1234), sw(3, 4, 0), lwz(5, 3, 0), HERE]);
    assert_eq!(e.r[5], 0x1234);
}
#[test]
fn reading_register_1_or_3_gives_the_number_and_vector_20() {
    for register in [1, 3] {
        // a handler at 0x20: l.ori r7,r0,0x20, then stay
        let mut e = launched();
        let code = [mfspr(3, 0, register), ori(5, 0, 1), HERE];
        let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
        e.mem_mut(DDR_BASE, bytes.len() as u32).unwrap().copy_from_slice(&bytes);
        e.mem_mut(0x20, 8).unwrap().copy_from_slice(&[ori(7, 0, 0x20).to_le_bytes(), HERE.to_le_bytes()].concat());
        e.enter(DDR_BASE, 0);
        // with the program's vectors chosen (bit 14 of the status register); without, the exception is the BootROM's and the run ends
        let chosen = register == 1;
        e.spr_write(0x18, if chosen { 0x4000 } else { 0 });
        e.step_slice();
        if chosen {
            assert_eq!((e.r[3], e.r[5], e.r[7], e.spr_peek(0x40)), (0x6580_3200, 0, 0x20, DDR_BASE + 4));
        } else {
            assert_eq!((e.r[7], e.stop_reason), (0, STOP_FAULT));
            assert!(said(&e, "it goes to the BootROM"));
        }
    }
    // 0x0300, read on the camera with no fault
    let e = program(&[mfspr(3, 0, 0x300), ori(5, 0, 1), HERE]);
    assert_eq!((e.r[5], e.stop_reason), (1, RUNNING));
}

// ---- the timers and the interrupts of a program in RAM

const fn mtspr(a: u32, b: u32, k: u32) -> u32 {
    0xc000_0000 | (k >> 11) << 21 | a << 16 | b << 11 | k & 0x7ff
}
#[test]
fn timers_1_to_3_count_for_a_program_that_only_reads_them() {
    for n in 1..4u32 {
        let base = 0x9800 + 0x10 * n;
        let mut e = launched();
        e.spr_write(0x8840, e.spr_peek(0x8840) & !(1 << (10 + n)));
        // the CPU's clock, period ffff: a stop watch of cycles
        e.spr_write(base, 9);
        e.spr_write(base + 8, 0xffff);
        e.spr_write(base + 4, 0);
        e.cycles += 6000;
        assert_eq!(e.spr_read(base + 4), 6000);
        // divided by 128, 100 times a second at 96 MHz: the count starts again at the period, and the line is pending until the status is written
        e.spr_write(base, 0x3809);
        e.spr_write(base + 8, 96_000_000 / 100 / 128 - 1);
        e.spr_write(base + 4, 0);
        e.spr_write(0x4800, 1 << n);
        e.spr_write(0x4804, 0);
        assert_eq!(e.spr_read(0x480c), 0);
        e.cycles += 96_000_000 / 100 + 128 * 5;
        assert_eq!((e.spr_read(base + 4), e.spr_read(0x480c)), (5, n));
        e.spr_write(0x98a8 + 4 * n, 0x20);
        assert_eq!(e.spr_read(0x480c), 0);
        // stopped (bits 0 and 3 clear), it keeps its count
        e.spr_write(base, 0x3800);
        e.cycles += 96_000;
        assert_eq!(e.spr_read(base + 4), 5);
        // with its clock stopped it stands still
        e.spr_write(base, 9);
        e.spr_write(base + 4, 0);
        e.spr_write(0x8840, e.spr_peek(0x8840) | 1 << (10 + n));
        e.cycles += 6000;
        assert_eq!(e.spr_read(base + 4), 0);
        assert!(said(&e, "with its clock stopped"));
        assert!(!said(&e, "unmodelled"), "{:?}", e.host.log);
    }
}
#[test]
fn an_interrupt_without_bit_14_of_spr_18_stops_the_camera() {
    // timer 1 every 0.1 ms, its line on, vector 0x50 let in: with bit 14 the handler at 0x50 runs, without it the run ends
    let run = |status: u32| {
        let mut e = launched();
        let code = [
            ori(3, 0, 0x3809), mtspr(0, 3, 0x9810), ori(3, 0, 74), mtspr(0, 3, 0x9818), mtspr(0, 0, 0x9814),
            ori(3, 0, 2), mtspr(0, 3, 0x4800), mtspr(0, 0, 0x4804), mtspr(0, 0, 0x50), ori(3, 0, status), mtspr(0, 3, 0x18), HERE,
        ];
        let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
        e.mem_mut(DDR_BASE, bytes.len() as u32).unwrap().copy_from_slice(&bytes);
        e.mem_mut(0x50, 8).unwrap().copy_from_slice(&[ori(7, 0, 0x50).to_le_bytes(), HERE.to_le_bytes()].concat());
        e.spr_write(0x8840, e.spr_peek(0x8840) & !(1 << 11));
        e.enter(DDR_BASE, 0);
        e.step_slice();
        e.step_slice();
        e
    };
    let e = run(0x4002);
    assert_eq!((e.r[7], e.stop_reason), (0x50, RUNNING));
    let e = run(2);
    assert_eq!((e.r[7], e.stop_reason), (0, STOP_FAULT));
    assert!(said(&e, "bit 14 of SPR CPU_SR (0018) clear"));
}

// ---- the free-running counter, the TE event, the capture

#[test]
fn the_free_running_counter_counts_the_cpus_clock() {
    let mut e = launched();
    e.spr_write(0x9900, 0);
    e.spr_write(0x9904, u32::MAX);
    e.spr_write(0x9908, 0);
    e.cycles += 1000;
    assert_eq!(e.spr_read(0x9908), 0);
    e.spr_write(0x9900, 0x42);
    e.cycles += 96_000;
    assert_eq!(e.spr_read(0x9908), 96_000);
    // while it runs a write to the count is lost
    e.spr_write(0x9908, 5);
    assert_eq!(e.spr_read(0x9908), 96_000);
    e.spr_write(0x9900, 0x40);
    e.cycles += 500;
    assert_eq!(e.spr_read(0x9908), 96_000);
    e.spr_write(0x9900, 0x42);
    assert_eq!(e.spr_read(0x9908), 0);
}
#[test]
fn the_te_event_comes_at_the_panels_period_without_an_option() {
    let mut e = launched();
    e.panel_hw_reset();
    e.spr_write(0x8010, e.spr_peek(0x8010) & !4);
    for command in [0xfd, 0x11, 0x35] {
        e.spr_write(0xa858, command);
    }
    e.spr_write(0xa800, 0x31);
    e.spr_write(0xa804, 0x10 << 8);
    let mut events = 0;
    // 624 ticks of 1/32768 s: 52.5 a second
    for _ in 0..1000 {
        e.cycles += 96_000;
        if e.spr_read(0xa804) & 0x10 != 0 {
            events += 1;
            e.spr_write(0xa804, 0x10 << 8);
        }
    }
    assert!((52..=53).contains(&events), "{events}");
    // looked at again after a long while without: the event of a pulse gone by is there, and once acknowledged the next comes with the
    // line's next rise, within one period, not at once
    e.cycles += 96_000_000;
    assert_ne!(e.spr_read(0xa804) & 0x10, 0);
    e.spr_write(0xa804, 0x0090_1000);
    assert_eq!(e.spr_read(0xa804) & 0x10, 0);
    let mut waited = 0;
    while e.spr_read(0xa804) & 0x10 == 0 {
        e.cycles += 9_600;
        waited += 1;
    }
    assert!((1..=191).contains(&waited), "{waited}");
}
#[test]
fn the_watchdog_reads_back_its_time_and_that_it_runs() {
    // as read on another camera with this chip: 5500 gives 0, 50006 gives 1e, 5001d gives 1d
    let mut e = launched();
    assert_eq!(e.spr_read(0x880c), 0x1d);
    for (written, read) in [(0x5500, 0), (0x5_0006, 0x1e), (0x5_001d, 0x1d), (0x5_0004, 0x1c)] {
        e.spr_write(0x880c, written);
        assert_eq!(e.spr_read(0x880c), read);
    }
}
/// One register of the sensor, over the I2C controller.
fn sensor_write(e: &mut Emu<Heard>, register: u32, value: u32) {
    e.spr_write(0x90a0, 0x80);
    for byte in [0x42, register, value] {
        e.spr_write(0x909c, byte);
        e.spr_write(0x90a0, 0x10);
    }
    e.spr_write(0x90a0, 0x40);
}
#[test]
fn the_sensor_sends_pictures_once_its_timing_registers_are_set_and_the_latch_clears_then() {
    let mut e = launched();
    e.set_lab(LabOptions { sensors: true, dvp: true, dvp_ms: 83.0, ..Default::default() });
    // the sensor's pins as its driver sets them, and the capture set up for 320 x 240, not yet running
    for (register, value) in [(0x804c, 0x5bfc), (0x810c, 0xfffc), (0x8348, 0xb43), (0xb180, 240 << 16 | 320), (0xb068, 320), (0xb060, DDR_BASE + 0x10_0000), (0xb064, DDR_BASE + 0x12_0000), (0xb008, 0x8_0000)] {
        e.spr_write(register, value);
    }
    let wait = |e: &mut Emu<Heard>| (0..300).for_each(|_| pass(e, 0.001));
    // the ID read and one write: no picture, the latch stays
    sensor_write(&mut e, 0xfd, 0);
    sensor_write(&mut e, 0x1d, 0x25);
    wait(&mut e);
    assert_ne!(e.spr_read(0xb008) & 0x8_0000, 0);
    // 349 writes that are not the table's do no better
    for _ in 0..349 {
        sensor_write(&mut e, 0x40, 0);
    }
    wait(&mut e);
    assert_ne!(e.spr_read(0xb008) & 0x8_0000, 0);
    assert!(said(&e, "timing registers"));
    // the table's timing registers: the latch clears at a frame's start, once the sensor input runs
    for (register, value) in [(0x09, 0x00), (0x0a, 0x80), (0x10, 0x07), (0x11, 0x04), (0x13, 0x37), (0x14, 0x01), (0x16, 0x01), (0x19, 0x22), (0x1c, 0x00), (0x1e, 0x58), (0x1f, 0x77), (0x20, 0x07), (0x24, 0x10), (0x25, 0x01), (0x27, 0x01), (0x29, 0x48)] {
        sensor_write(&mut e, register, value);
    }
    wait(&mut e);
    assert_eq!((e.spr_read(0xb008) & 0x8_0000, e.spr_read(0xb00c) & 2), (0x8_0000, 0));
    // running, with a picture asked for: it comes
    e.spr_write(0xb018, 0x24_0000);
    e.spr_write(0xb000, 0x287);
    wait(&mut e);
    assert_eq!((e.spr_read(0xb008) & 0x8_0000, e.spr_read(0xb00c) & 2), (0, 2));
    assert!(e.mem(DDR_BASE + 0x10_0000, 320).unwrap().iter().any(|&b| b != 0));
    // the data pins as outputs: nothing more comes in
    e.spr_write(0xb00c, 0xffff_ffff);
    e.spr_write(0x804c, 0);
    e.spr_write(0xb018, 0x24_0000);
    wait(&mut e);
    assert_eq!(e.spr_read(0xb00c) & 2, 0);
    assert!(said(&e, "the sensor's clock or data pins are not set up"));
}

/// A program file that breaks a rule of the format is refused with the rule's name: here a piece linked for on-chip RAM, and pieces whose
/// places in the file and addresses differ modulo 512.
#[test]
fn a_refused_program_file_is_told_which_rule_it_breaks() {
    let good = file("images/demo.elf");
    let refusal = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut bad = good.clone();
        change(&mut bad);
        launch::load(&mut Emu::new(Heard::default()), &bad, &mut |_| ()).unwrap_err()
    };
    // the first PT_LOAD is the second program header, at 52 + 32: p_vaddr at +8, p_paddr at +12
    let onchip = refusal(&|f| (f[84 + 8..84 + 12].fill(0), f[84 + 12..84 + 16].fill(0)).0);
    assert!(onchip.contains("outside the PSRAM"), "{onchip}");
    let shifted = refusal(&|f| (f[84 + 8] ^= 4, f[84 + 12] ^= 4).0);
    assert!(shifted.contains("modulo 512"), "{shifted}");
    let entry = refusal(&|f| f[24..28].copy_from_slice(&0x0230_0000u32.to_le_bytes()));
    assert!(entry.contains("entry address is not in"), "{entry}");
}

/// The sensors' bus is on PD13 and PD15 only when the pin mux says so and both pins are the peripheral's: without, no byte is acknowledged.
#[test]
fn the_i2c_bus_reaches_the_sensor_only_with_its_pins_routed() {
    let mut e = launched();
    e.set_lab(LabOptions { sensors: true, ..Default::default() });
    e.spr_write(0x8868, 0x1000); // the selfie sensor asleep, the front one answers
    let addressed = |e: &mut Emu<Heard>| {
        e.spr_write(0x90a0, 0x80);
        e.spr_write(0x909c, 0x42);
        e.spr_write(0x90a0, 0x10);
        let status = e.spr_read(0x90a4);
        e.spr_write(0x90a0, 0x40);
        status & 0x81
    };
    e.spr_write(0x8348, 3);
    e.spr_write(0x810c, 0x2000);
    assert_eq!(addressed(&mut e), 0x81, "PD15 is not the peripheral's");
    assert!(said(&e, "the I2C bus is used, but its pins are not given to the peripheral"));
    e.spr_write(0x810c, 0xa000);
    assert_eq!(addressed(&mut e), 1);
    e.spr_write(0x8348, 0);
    assert_eq!(addressed(&mut e), 0x81, "the pin mux");
}

/// Buffers off the multiples the reference gives: the peripherals work all the same, and the log says so.
#[test]
fn a_buffer_off_its_multiple_is_said_and_used() {
    let mut e = launched();
    e.dma_aligned("the compositor's plane of brightness", 0xc828, DDR_BASE + 0x2c, 32);
    assert!(said(&e, "the compositor's plane of brightness is given a buffer at 0200002c (COMP_YADR (c828)), not a multiple of 32"));
    let lines = e.host.log.len();
    e.dma_aligned("the compositor's plane of brightness", 0xc828, DDR_BASE + 0x40, 32);
    assert_eq!(e.host.log.len(), lines);
}

/// Text sent without an end of line is shown at the end of the run.
#[test]
fn the_uart_shows_an_unfinished_line_at_the_end() {
    let mut e = launched();
    for (register, value) in [(0x8340, 0xc0), (0x8100, 0x80), (0x9080, 0x10)] {
        e.spr_write(register, value);
    }
    b"no end".iter().for_each(|&c| e.spr_write(0x9088, c as u32));
    assert!(e.host.uart.is_empty());
    e.uart_flush();
    assert_eq!(e.host.uart, ["no end"]);
}
/// The alarm's time reads back with command 50 what command 51 wrote.
#[test]
fn the_alarm_reads_back() {
    let mut e = launched();
    let command = |e: &mut Emu<Heard>, bytes: &[u32]| -> Vec<u32> {
        e.spr_write(0x88e0, e.spr_peek(0x88e0) | 0x140);
        let answers = bytes.iter().map(|&b| (e.spr_write(0x88ec, b), e.spr_read(0x88ec)).1).collect();
        e.spr_write(0x88e0, e.spr_peek(0x88e0) & !0x100);
        answers
    };
    command(&mut e, &[0x51, 0x12, 0x34, 0x56, 0x78]);
    assert_eq!(command(&mut e, &[0x50, 0, 0, 0, 0])[1..], [0x12, 0x34, 0x56, 0x78]);
}

// ---- what programs written from the reference alone ran into: the panel at a launch, frames nobody sees, the PMIC's bus, the rates

/// The panel's command or data bytes through the controller.
fn panel_bytes(e: &mut Emu<Heard>, data: bool, bytes: &[u32]) {
    e.spr_write(0x8010, e.spr_peek(0x8010) & !4 | (data as u32) << 2);
    for &byte in bytes {
        e.spr_write(0xa858, byte);
    }
}
/// A whole picture of 320 x 240 at `DDR_BASE + 0x10_0000`, sent with these sizes and parts; the panel's window is set for it first.
fn frame(e: &mut Emu<Heard>, memory: u32, out: u32, parts: u32) {
    let (luma, chroma) = (DDR_BASE + 0x10_0000, DDR_BASE + 0x20_0000);
    let (w, h) = ((out & 0xffff) + 1, (out >> 16) + 1);
    panel_bytes(e, false, &[0x2a]);
    panel_bytes(e, true, &[0, 0, (w - 1) >> 8, (w - 1) & 255]);
    panel_bytes(e, false, &[0x2b]);
    panel_bytes(e, true, &[0, 0, (h - 1) >> 8, (h - 1) & 255]);
    panel_bytes(e, false, &[0x2c]);
    e.spr_write(0x8010, e.spr_peek(0x8010) | 4);
    let turned = parts >> 8 & 4 != 0;
    let first = if turned { 319 } else { 0 };
    for (register, value) in [
        (0xa800, 0), (0xc800, 0), (0xa804, 0x0080_9f00), (0xc80c, 0), (0xc810, out), (0xc820, memory), (0xc824, 0), (0xc828, luma + first),
        (0xc830, chroma + first), (0xc82c, 80), (0xc834, 80), (0xc920, 0x10000), (0xc924, 0x10000), (0xc928, out), (0xc92c, out), (0xc818, parts),
        (0xa840, w), (0xa844, h), (0xa848, w - 1), (0xa84c, h - 1), (0xa854, 0x257ff), (0xa85c, 0x0210_0008), (0xa800, 0x11), (0xc800, 3), (0xa800, 0x13),
    ] {
        e.spr_write(register, value);
    }
    pass(e, 0.02);
    assert_ne!(e.spr_read(0xc80c) & 1, 0, "the frame ends");
}
fn light(e: &mut Emu<Heard>) {
    for bytes in [[0x54, 0], [0x55, 0x61]] {
        e.spr_write(0x88e0, e.spr_peek(0x88e0) | 0x140);
        e.spr_write(0x88ec, bytes[0]);
        e.spr_write(0x88ec, bytes[1]);
        e.spr_write(0x88e0, e.spr_peek(0x88e0) & !0x100);
    }
}
fn seen(e: &Emu<Heard>) -> bool {
    let mut picture = std::vec![0u32; VIEW_W * VIEW_H];
    e.render_argb(&mut picture);
    picture.iter().any(|&p| p != 0xff00_0000)
}

/// A launch into RAM finds the panel as the stock firmware leaves it, awake and on with its pulses, and the backlight dark, as read on the
/// camera in the loader. A start from the flash finds the panel as after its reset; `panel_not_set_up` gives a launch that too.
#[test]
fn a_launch_finds_the_panel_awake_and_on_and_the_backlight_dark() {
    let mut e = launched();
    assert!(e.te_on() && !e.backlight() && !seen(&e));
    frame(&mut e, 0x00ef_013f, 0x00ef_013f, 0x52081);
    assert!(!seen(&e));
    light(&mut e);
    assert!(seen(&e), "with the backlight alone, a picture");
    assert!(said(&e, "backlight ON"));
    for reset in [Emu::<Heard>::stock_reset, Emu::<Heard>::panel_not_set_up] {
        let mut e = launched();
        reset(&mut e);
        assert!(!e.te_on());
        e.pmic[0x54] |= 0x40;
        assert!(!seen(&e), "asleep and off: nothing with the backlight alone");
        e.panel_byte(0x11, false);
        assert!(!seen(&e));
        e.panel_byte(0x29, false);
        assert!(seen(&e));
    }
}
/// Half a second after a frame of which nothing can be seen, the log says which of the three holds; not for a first picture lit soon after.
#[test]
fn frames_that_cannot_be_seen_are_said_with_the_reason() {
    for (commands, dark, what) in [
        (&[][..], false, "nothing can be seen: the panel is asleep (no command 11 since its reset), the display is off (no command 29 since its reset)"),
        (&[0x11][..], false, "nothing can be seen: the display is off (no command 29 since its reset)"),
        (&[0x29][..], false, "nothing can be seen: the panel is asleep (no command 11 since its reset)"),
        (&[0x11, 0x29][..], true, "nothing can be seen: the backlight is dark (bit 6 of the PMIC's register 0x54 is clear)"),
    ] {
        let mut e = launched();
        e.panel_hw_reset();
        panel_bytes(&mut e, false, &[0xfd, 0x3a]);
        panel_bytes(&mut e, true, &[0x55]);
        panel_bytes(&mut e, false, commands);
        if !dark {
            light(&mut e);
        }
        frame(&mut e, 0x00ef_013f, 0x00ef_013f, 0x52081);
        for _ in 0..400 {
            pass(&mut e, 0.001);
        }
        assert!(!said(&e, "nothing can be seen"), "not before half a second");
        for _ in 0..200 {
            pass(&mut e, 0.001);
        }
        assert!(said(&e, what), "{:?}", e.host.log);
        assert_eq!(e.host.log.iter().filter(|l| l.contains("nothing can be seen")).count(), 1);
    }
    // the reference's order: the picture first, then the backlight
    let mut e = launched();
    frame(&mut e, 0x00ef_013f, 0x00ef_013f, 0x52081);
    pass(&mut e, 0.1);
    light(&mut e);
    for _ in 0..1000 {
        pass(&mut e, 0.001);
    }
    assert!(!said(&e, "nothing can be seen"));
}
#[test]
fn a_frame_with_pe2_low_is_said_to_go_as_commands() {
    let mut e = launched();
    frame(&mut e, 0x00ef_013f, 0x00ef_013f, 0x52081);
    assert!(!said(&e, "frame sent as commands"));
    e.spr_write(0x8010, e.spr_peek(0x8010) & !4);
    for (register, value) in [(0xa804, 0x0080_9f00), (0xc80c, 0), (0xa800, 0x11), (0xc800, 3), (0xa800, 0x13)] {
        e.spr_write(register, value);
    }
    assert!(said(&e, "frame sent as commands: PE2 is low"));
}
/// Command 01 and the reset line are told apart in the log, and leave the same panel.
#[test]
fn the_panels_two_resets_are_named_apart() {
    let mut e = launched();
    panel_bytes(&mut e, false, &[0x01]);
    assert!(said(&e, "panel: software reset (command 01)") && !said(&e, "hardware reset") && !e.te_on());
    let mut e = launched();
    e.verbose = 1;
    e.spr_write(0x8874, 0x300);
    assert!(said(&e, "panel: hardware reset (the reset line)") && !said(&e, "software reset") && !e.te_on());
}
/// Two commands in one selection: the second is not carried out, and the log says so. What the camera's chip does is not known.
#[test]
fn the_pmic_takes_one_command_to_a_selection() {
    let mut e = launched();
    e.spr_write(0x88e0, e.spr_peek(0x88e0) | 0x140);
    for byte in [0x54, 0, 0x55, 0x61] {
        e.spr_write(0x88ec, byte);
    }
    e.spr_write(0x88e0, e.spr_peek(0x88e0) & !0x100);
    assert!(!e.backlight());
    assert!(said(&e, "PMIC: bytes after a finished command in one selection are ignored: deselect between commands"));
    let mut e = launched();
    light(&mut e);
    assert!(e.backlight() && !said(&e, "PMIC: bytes after"));
    // the clock's commands take four bytes and more
    e.spr_write(0x88e0, e.spr_peek(0x88e0) | 0x140);
    for byte in [0xe0, 0, 0, 0, 0] {
        e.spr_write(0x88ec, byte);
    }
    assert!(!said(&e, "PMIC: bytes after"));
}
/// The UART's rate is the CPU's clock / (divider + 1): the stock firmware's divider, for 144 MHz, gives 76800 at the 96 MHz of a launch.
#[test]
fn the_uarts_rate_follows_the_clock_and_the_divider() {
    let mut e = launched();
    send(&mut e, "a\n");
    assert!(said(&e, "UART: 76800 baud (CPU clock 96000000 Hz, divider 1249), not 115200"), "{:?}", e.host.log);
    assert!(said(&e, "The divider for 115200 at this clock is 832"));
    assert_eq!(e.host.uart, ["a"], "shown all the same");
    e.spr_write(0x9084, 832);
    send(&mut e, "b\n");
    assert!(said(&e, "UART: 115246 baud (CPU clock 96000000 Hz, divider 832)"));
    send(&mut e, "c\n");
    assert_eq!(e.host.log.iter().filter(|l| l.starts_with("UART: ")).count(), 2, "once for each rate");
    // the clock changed and the divider left: said again
    e.spr_write(0x885c, 0x112a_8800);
    e.spr_write(0x8858, 0x1623);
    send(&mut e, "d\n");
    assert!(said(&e, "UART: 172869 baud (CPU clock 144000000 Hz, divider 832), not 115200"));
    assert_eq!(e.spr_read(0x9084), 0, "the divider reads 0");
}
/// The rates of the reference's table, at 144 MHz and at 96 MHz, where each is two thirds: measured there on another camera for the codes 0,
/// 4, 6 and 8.
#[test]
fn the_sounds_rate_is_the_tables_times_the_clock() {
    let table = [(0, 48000), (1, 44100), (2, 32000), (4, 24000), (5, 22050), (6, 16000), (8, 12000), (9, 11025), (10, 8000)];
    for (hz, coefficient) in [(144_000_000u64, 0x112a_8800), (96_000_000, 0x0b71_b000)] {
        for (code, rate) in table {
            let mut e = launched();
            e.spr_write(0x885c, coefficient);
            e.spr_write(0x8858, 0x1623);
            e.spr_write(0x915c, 0x4000_0000 | code << 4);
            e.spr_write(0x9148, DDR_BASE + 0x1000);
            e.spr_write(0x9158, 16000);
            e.spr_write(0x914c, 8);
            let wanted = ((rate as u64 * hz + 72_000_000) / 144_000_000) as u32;
            assert_eq!(e.a_rate, wanted, "code {code} at {hz}");
            assert!(said(&e, &std::format!("sound: plays at {wanted} samples a second")) && !said(&e, "not one of the known"));
            // and that many are played in a second
            let before = e.host.sound.len();
            pass(&mut e, 0.25);
            assert!((e.host.sound.len() - before).abs_diff(wanted as usize / 4) <= 1, "code {code} at {hz}");
        }
    }
    let mut e = launched();
    e.spr_write(0x915c, 0x4000_0000 | 3 << 4);
    e.spr_write(0x914c, 8);
    assert!(said(&e, "audio rate code 3 is not one of the known ones"));
}
/// A change of the clock while a block plays changes the rate from there on, and the log says so.
#[test]
fn the_sounds_rate_follows_a_change_of_the_clock() {
    let mut e = launched();
    e.spr_write(0x915c, 0x4000_0000 | 6 << 4);
    e.spr_write(0x9148, DDR_BASE + 0x1000);
    e.spr_write(0x9158, 32000);
    e.spr_write(0x914c, 8);
    assert_eq!(e.a_rate, 10667);
    pass(&mut e, 0.1);
    e.spr_write(0x885c, 0x112a_8800);
    e.spr_write(0x8858, 0x1623);
    assert_eq!(e.a_rate, 16000);
    assert!(said(&e, "sound: the rate changes while a block plays, 10667 to 16000 samples a second"));
}
/// The reference's landscape picture in the panel's order (320 x 240 in memory, 240 x 320 out, order 4) is a configuration whose sizes match;
/// the two it names as wrong are not.
#[test]
fn the_landscape_picture_in_the_panels_order_has_matching_sizes() {
    let mut e = launched();
    frame(&mut e, 0x00ef_013f, 0x013f_00ef, 0x52481);
    assert!(!said(&e, "sizes that do not match"), "{:?}", e.host.log);
    let mut e = launched();
    frame(&mut e, 0x00ef_013f, 0x00ef_013f, 0x52081);
    assert!(!said(&e, "sizes that do not match"));
    // all three sizes as in memory with order 4, and all three turned
    for (memory, out) in [(0x00ef_013f, 0x00ef_013f), (0x013f_00ef, 0x013f_00ef)] {
        let mut e = launched();
        for (register, value) in [(0xc810, 0x013f_00ef), (0xc820, memory), (0xc828, DDR_BASE + 0x10_0000 + 319), (0xc830, DDR_BASE + 0x20_0000 + 319),
            (0xc82c, 80), (0xc834, 80), (0xc928, out), (0xc92c, out), (0xc818, 0x52481), (0xa854, 0x257ff), (0xa800, 0x11), (0xc800, 3), (0xa800, 0x13)] {
            e.spr_write(register, value);
        }
        assert!(said(&e, "sizes that do not match"), "{:?}", e.host.log);
    }
}
/// A transfer started with bit 1 of the card controller's control register still set, as the set-up leaves it: done, and said.
#[test]
fn a_card_transfer_with_bit_1_of_the_control_set_is_said() {
    for (clear, told) in [(false, true), (true, false)] {
        let mut e = launched();
        e.set_lab(LabOptions { sd_image: Some(std::vec![0x77; 4 << 20]), ..Default::default() });
        for (register, value) in [(0x9880, 0), (0x9880, 0x42), (0x9888, 239), (0x9884, 0), (0x9880, 0x43)] {
            e.spr_write(register, value);
        }
        card_command(&mut e, 0, 0, 2);
        card_command(&mut e, 8, 0x1aa, 1);
        card_command(&mut e, 55, 0, 1);
        card_command(&mut e, 41, 0x40ff_8000, 1);
        card_command(&mut e, 2, 0, 3);
        let address = card_command(&mut e, 3, 0, 1) & 0xffff_0000;
        card_command(&mut e, 7, address, 5);
        let to = DDR_BASE + 0x1000;
        e.spr_write(0x9890, to);
        e.spr_write(0x9884, 1 << 15);
        e.spr_write(0x9894, 512);
        e.spr_write(0x9884, e.spr_peek(0x9884) | 0x10);
        if clear {
            e.spr_write(0x9880, e.spr_peek(0x9880) & !2);
        }
        card_command(&mut e, 17, 3, 1);
        e.cycles += 144_000;
        assert_ne!(e.spr_read(0x9880) & 1 << 15, 0);
        assert_eq!(e.mem(to, 512).unwrap(), &[0x77; 512][..], "read either way");
        assert_eq!(said(&e, "sd: a transfer is started with bit 1 of SD_CON (9880) still set"), told);
    }
}
/// A read command sent before any receiving is armed: said, and no data; armed as the reference has it, nothing is said and the sector comes.
/// The later writes of the whole event register, which have bit 4 clear, do not take the receiving back.
#[test]
fn a_read_command_with_no_receiving_armed_is_said() {
    for armed in [true, false] {
        let mut e = launched();
        e.set_lab(LabOptions { sd_image: Some(std::vec![0x77; 4 << 20]), ..Default::default() });
        for (register, value) in [(0x9880, 0), (0x9880, 0x42), (0x9888, 239), (0x9884, 0), (0x9880, 0x43)] {
            e.spr_write(register, value);
        }
        card_command(&mut e, 0, 0, 2);
        card_command(&mut e, 8, 0x1aa, 1);
        card_command(&mut e, 55, 0, 1);
        card_command(&mut e, 41, 0x40ff_8000, 1);
        card_command(&mut e, 2, 0, 3);
        let address = card_command(&mut e, 3, 0, 1) & 0xffff_0000;
        card_command(&mut e, 7, address, 5);
        let to = DDR_BASE + 0x1000;
        e.mem_mut(to, 512).unwrap().fill(0);
        e.spr_write(0x9890, to);
        e.spr_write(0x9884, 1 << 15);
        e.spr_write(0x9894, 512);
        if armed {
            e.spr_write(0x9884, 0x10); // bit 4 alone, a write of its own
        }
        e.spr_write(0x9880, e.spr_peek(0x9880) & !2);
        // the command writes the register three times more: the acknowledge, the kind of reply, the acknowledge
        card_command(&mut e, 17, 3, 1);
        e.cycles += 144_000;
        assert_eq!(e.spr_read(0x9880) & 1 << 15 != 0, armed);
        assert_eq!(e.mem(to, 512).unwrap(), &[if armed { 0x77 } else { 0 }; 512][..]);
        assert_eq!(said(&e, "sd: command 17 (read) is sent with no receiving armed"), !armed, "{:?}", e.host.log);
    }
}
/// No card given: a program in RAM finds an empty slot. Its commands end with "no reply", the log says why, once, and none of the
/// controller's registers is called unmodelled.
#[test]
fn without_a_card_the_slot_is_empty_and_said_to_be() {
    let mut e = launched();
    let arbiter = e.spr_read(0x9280);
    e.spr_write(0x9280, arbiter | 0x1000);
    for (register, value) in [(0x9880, 0), (0x9880, 0x42), (0x9888, 239), (0x9884, 0), (0x9880, 0x43)] {
        e.spr_write(register, value);
    }
    for (number, argument, kind) in [(0, 0, 2), (8, 0x1aa, 1), (55, 0, 1)] {
        e.spr_write(0x9898, number + 0x40);
        e.spr_write(0x989c, argument);
        e.spr_write(0x9884, 1 << 17);
        assert_eq!(e.spr_read(0x9880) & 1 << 17, 0, "acknowledged");
        e.spr_write(0x988c, 0x2000);
        e.spr_write(0x9884, kind);
        assert_eq!(e.spr_read(0x9880), 0x43 | 1 << 17 | 1 << 19, "command {number}: done, no reply");
        e.spr_read(0x989c);
    }
    let lines = e.host.log.iter().filter(|l| l.contains("there is no card in the slot (give one with --sd FILE)")).count();
    assert_eq!(lines, 1, "{:?}", e.host.log);
    assert!(!said(&e, "unmodelled"), "{:?}", e.host.log);
}

// ---- what the log says of a register, and the pulls

#[test]
fn the_copy_channels_the_rotation_engine_and_two_more_are_not_called_unmodelled() {
    let mut e = launched();
    for register in [0x8900, 0x8910, 0x892c, 0x898c, 0x89a8, 0x88e4, 0x8884, 0xf818, 0xf860, 0xf800] {
        e.spr_write(register, 0);
        e.spr_read(register);
    }
    assert!(!said(&e, "unmodelled"), "{:?}", e.host.log);
    e.spr_write(0x8988, 0);
    e.spr_read(0x8930);
    assert!(said(&e, "write to unmodelled SPR SPR_8988 (8988)") && said(&e, "read of unmodelled SPR 8930"));
}

#[test]
fn an_input_with_nothing_on_it_follows_its_pulls() {
    // PB3: no use known on this camera, and it follows its pulls there. Its level register holds 0,
    // then 1; bank B is at + 4
    let (level, direction, up, down, peripheral) = (0x8004, 0x8044, 0x8084, 0x80c4, 0x8104);
    let pb3 = |e: &mut Emu<Heard>| e.spr_read(level) >> 3 & 1;
    let peek = |e: &Emu<Heard>, register: u32| e.spr_peek(register as u16);
    let mut e = launched();
    for register in [level, direction, up, down, peripheral] {
        e.spr_write(register, peek(&e, register) & !8);
    }
    e.spr_write(direction, peek(&e, direction) | 8);
    assert_eq!(pb3(&mut e), 0, "no pull: what the level holds");
    e.spr_write(up, 8);
    assert_eq!(pb3(&mut e), 1, "pull-up");
    e.spr_write(direction, peek(&e, direction) & !8);
    assert_eq!(pb3(&mut e), 0, "an output reads its level");
    e.spr_write(direction, peek(&e, direction) | 8);
    e.spr_write(peripheral, peek(&e, peripheral) | 8);
    assert_eq!(pb3(&mut e), 0, "a peripheral's pin is not judged");
    e.spr_write(peripheral, peek(&e, peripheral) & !8);
    e.spr_write(up, 0);
    e.spr_write(level, peek(&e, level) | 8);
    assert_eq!(pb3(&mut e), 1, "no pull: what the level holds");
    e.spr_write(down, 8);
    assert_eq!(pb3(&mut e), 0, "pull-down");
    // PB2 reads 0 all the same, as on the camera, and so does PB9, which is not there
    for pin in [4, 0x200] {
        e.spr_write(direction, peek(&e, direction) | pin);
        e.spr_write(peripheral, peek(&e, peripheral) & !pin);
        e.spr_write(level, peek(&e, level) | pin);
        e.spr_write(up, pin);
        assert_eq!(e.spr_read(level) & pin, 0);
    }
    // PB1 has a line in the board's table (an input, what is on it unknown): its pulls change nothing here
    e.spr_write(direction, peek(&e, direction) | 2);
    e.spr_write(up, 2);
    assert_eq!(e.spr_read(level) >> 1 & 1, peek(&e, level) >> 1 & 1);
}

#[test]
fn a_write_to_the_jpeg_line_count_other_than_8_and_320_is_said() {
    let mut e = launched();
    e.spr_write(0xc0a4, 8);
    e.spr_write(0xc0a4, 0x320);
    assert!(!said(&e, "JPEG: c0a4"));
    e.spr_write(0xc0a4, 0x1234);
    assert!(said(&e, "JPEG: JPEG0_ELINECNT (c0a4) = 1234"));
}

// ---- the vectors' base

/// Timer 1 every 0.1 ms on vector 0x50, with the vectors' base given and a handler written at `handler` (or none), then an instruction
/// with no meaning: r7 is 0x50 once the interrupt's handler ran, r8 is 0x70 once the exception's did.
fn with_base(base: u32, handler: Option<u32>) -> Emu<Heard> {
    let mut e = launched();
    let code = [
        ori(3, 0, 0x3809), mtspr(0, 3, 0x9810), ori(3, 0, 74), mtspr(0, 3, 0x9818), mtspr(0, 0, 0x9814),
        ori(3, 0, 2), mtspr(0, 3, 0x4800), mtspr(0, 0, 0x4804), movhi(4, base >> 16), ori(4, 4, base & 0xffff), mtspr(0, 4, 0x50),
        ori(3, 0, 0x4002), mtspr(0, 3, 0x18), HERE,
    ];
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
    e.mem_mut(DDR_BASE, bytes.len() as u32).unwrap().copy_from_slice(&bytes);
    e.mem_mut(DDR_BASE + 0x8000, 0x100).unwrap().fill(0);
    if let Some(at) = handler {
        // the handler: r7 = 0x50, then `l.adrp`, which this CPU does not have, whose handler sets r8 and stays
        e.mem_mut(at + 0x50, 8).unwrap().copy_from_slice(&[ori(7, 0, 0x50).to_le_bytes(), 0x0860_0000u32.to_le_bytes()].concat());
        e.mem_mut(at + 0x70, 8).unwrap().copy_from_slice(&[ori(8, 0, 0x70).to_le_bytes(), HERE.to_le_bytes()].concat());
    }
    e.spr_write(0x8840, e.spr_peek(0x8840) & !(1 << 11));
    e.enter(DDR_BASE, 0);
    e.step_slice();
    e.step_slice();
    e
}
#[test]
fn interrupts_and_exceptions_go_to_the_base_of_spr_50_plus_the_vector() {
    let high = DDR_BASE + 0x8000;
    let e = with_base(0, Some(0));
    assert_eq!((e.r[7], e.r[8], e.pc), (0x50, 0x70, 0x74), "base 0: {:?}", e.host.log);
    assert!(!said(&e, "holds no code"));
    let e = with_base(high, Some(high));
    assert_eq!((e.r[7], e.r[8], e.pc), (0x50, 0x70, high + 0x74), "a base in the PSRAM: {:?}", e.host.log);
    assert!(!said(&e, "holds no code"));
    // the handlers at 0, the base elsewhere: the CPU does not come to them, and the log says where it went
    let e = with_base(high, Some(0));
    assert_eq!((e.r[7], e.r[8]), (0, 0));
    assert!(said(&e, "interrupt for vector 50, base 02008000 (SPR CPU_VBASE (0050)): the slot at 02008050 holds no code"), "{:?}", e.host.log);
}

/// Two halves of brightness, 32 x 16, encoded to `to`; the size in the file's header, and the file decoded again.
fn encoded(to: (u32, u32), ratios: (u32, u32)) -> (Emu<Heard>, Option<(u32, u32, Vec<u8>)>) {
    const TABLES: u32 = 0x66000;
    let (luma, vu, out, back) = (0x0210_0000u32, 0x0210_1000u32, 0x0212_0000u32, 0x0218_0000u32);
    let mut e = launched();
    e.spr_write(0x8840, e.sprv[0x8840] & !(1 << 31));
    e.spr_write(0x8880, e.sprv[0x8880] | 4);
    for y in 0..16 {
        for x in 0..32 {
            e.mem_mut(luma + y * 32 + x, 1).unwrap()[0] = if x < 16 { 40 } else { 200 };
        }
    }
    e.mem_mut(vu, 256).unwrap().fill(128);
    // quantizers of 1; DC sizes 0 to 11 on 4 bits; AC: end of block and a run of 0 with sizes 1 to 10, on 4 bits
    e.mem_mut(TABLES, 128).unwrap().fill(1);
    for n in 0..4u32 {
        let symbols = if n < 2 { 12u32 } else { 11 };
        e.mem_mut(TABLES + 128 + 16 * n + 3, 1).unwrap()[0] = symbols as u8;
        for s in 0..symbols {
            e.mem_mut(TABLES + [192, 220, 248, 426][n as usize] + s, 1).unwrap()[0] = s as u8;
            let entry = (3u16 << 12 | s as u16).to_le_bytes();
            e.mem_mut([0x66c00, 0x66c20, 0x66800, 0x66a00][n as usize] + 2 * s, 2).unwrap().copy_from_slice(&entry);
        }
    }
    for (register, value) in [
        (0xc000, 0x0440_ec01), (0xc00c, to.0 << 16 | to.1), (0xc078, 32 << 16 | 16), (0xc07c, ratios.0), (0xc080, ratios.1), (0xc010, out),
        (0xc014, (out + 0x20000) | 0x3000_0000), (0xc020, luma), (0xc024, vu), (0xc000, 0x0440_ed01), (0xc0a4, 8), (0xc0a4, 800),
    ] {
        e.spr_write(register, value);
    }
    if e.sprv[0xc040] & 0x40 == 0 {
        return (e, None);
    }
    let file = e.mem(out, e.sprv[0xc01c] - out).unwrap().to_vec();
    let find = |marker: u8| file.windows(2).position(|p| p == [0xff, marker]).unwrap();
    let (frame, scan) = (find(0xc0), find(0xda));
    let size = |at: usize| u16::from_be_bytes([file[at], file[at + 1]]) as u32;
    let (w, h) = (size(frame + 7), size(frame + 5));
    // the decoder's tables, for the same codes
    let t = 0x66400;
    e.mem_mut(t, 796).unwrap().fill(0);
    e.mem_mut(t, 128).unwrap().fill(1);
    for j in 0..4u32 {
        let count = if j < 2 { 12u32 } else { 11 };
        let mut code = 0u32;
        for k in 0..16 {
            e.mem_mut(t + 256 + 32 * j + 2 * k, 2).unwrap().copy_from_slice(&(code as u16).to_le_bytes());
            e.mem_mut(t + 384 + 16 * j + k, 1).unwrap()[0] = if k > 3 { count as u8 } else { 0 };
            code = (code + if k == 3 { count } else { 0 }) * 2;
        }
        for s in 0..count {
            e.mem_mut(t + [448, 460, 472, 634][j as usize] + s, 1).unwrap()[0] = s as u8;
        }
    }
    let data = out + scan as u32 + 14;
    let pitch = w.next_multiple_of(32);
    for (register, value) in [
        (0xc000, 0), (0xc0b0, 0xffff_ffff), (0xc000, 0x6000_0023), (0xc00c, w << 16 | h), (0xc010, back), (0xc014, back + pitch * h), (0xc020, data & !3),
        (0xc02c, (data & 3) * 8), (0xc034, 0), (0xc04c, 0x349d_2412), (0xc078, w << 16 | h), (0xc0c0, w << 16 | pitch), (0xc000, 0x6000_0063),
    ] {
        e.spr_write(register, value);
    }
    assert!(e.sprv[0xc040] & 0x40 != 0, "{:?}", e.host.log);
    let picture = (0..w * h).map(|i| e.mem(back + i / w * pitch + i % w, 1).unwrap()[0]).collect();
    (e, Some((w, h, picture)))
}
#[test]
fn the_jpeg_encoder_enlarges_to_the_size_of_the_file() {
    for (to, ratios) in [((32, 16), (0x10000, 0x10000)), ((96, 64), (0x5556, 0x4000))] {
        let (e, file) = encoded(to, ratios);
        let (w, h, picture) = file.expect("a file");
        assert_eq!((w, h), to);
        for (i, &p) in picture.iter().enumerate() {
            let wanted = if (i as u32 % w) < w / 2 { 40 } else { 200 };
            assert!((p as i32 - wanted).abs() <= 3, "{to:?}: pixel {i}: {p}, not {wanted}");
        }
        assert!(!said(&e, "are not those of the sizes"));
    }
}
#[test]
fn the_jpeg_encoder_does_not_reduce_and_wrong_ratios_are_said() {
    let (e, file) = encoded((16, 16), (0x20000, 0x10000));
    assert!(file.is_none() && said(&e, "does not reduce"));
    let (e, file) = encoded((64, 32), (0x10000, 0x10000));
    assert!(file.is_some() && said(&e, "are not those of the sizes"));
}

// ---- what each clock gate stops, as measured on the camera

#[test]
fn the_uart_and_the_copy_channels_have_clock_gates() {
    let mut e = launched();
    assert_eq!(e.spr_read(0x908c) & 2, 2);
    e.spr_write(0x8840, e.spr_peek(0x8840) | 1 << 19);
    assert_eq!(e.spr_read(0x908c) & 2, 0);
    for bit in [4, 8] {
        let mut e = launched();
        e.spr_write(0x8840, e.spr_peek(0x8840) | 1 << bit);
        let copy = [(0, 8), (0, 1), (4, DDR_BASE + 0x1000), (8, DDR_BASE + 0x2000), (12, 7)];
        for (register, value) in copy {
            e.spr_write(0x8900 + register, value);
        }
        assert_eq!(e.spr_read(0x8900) & 2, 0);
        assert!(said(&e, "with its clock stopped"));
    }
}
#[test]
fn four_clock_gates_stop_the_cpu() {
    for (bit, pc, stops) in [
        (0, 0x3800, true), (1, 0x3800, true), (2, 0x3800, false), (5, 0x3800, false),
        (2, DDR_BASE, true), (5, DDR_BASE, true), (3, DDR_BASE, false),
    ] {
        let mut e = launched();
        e.pc = pc;
        e.spr_write(0x8840, e.spr_peek(0x8840) | 1 << bit);
        assert_eq!(e.stop_reason == STOP_FAULT, stops, "bit {bit} at {pc:x}");
    }
}
#[test]
fn a_program_reads_the_factory_words_as_0() {
    let mut e = launched();
    crate::launch::stock_leaves(&mut e);
    for _ in 0..3 {
        e.spr_write(0x9940, 0);
        assert_eq!((e.spr_read(0x9944) & 8, e.spr_read(0x9940)), (8, 0));
    }
}
