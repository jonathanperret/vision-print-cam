//! USB in the emulator: the debug link, then a disk in RAM until it is ejected or left, then the debug link again.
//! With a card in (`--sd`) that starts, the disk is the card.
#![no_std]
use jt5295::{
    console, end, println, sd, service, time,
    global::Global,
    usb::{self, disk::{self, Medium, Read, Sense}},
};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {
        service::main()
    }
}

const BLOCKS: usize = 512;
#[repr(align(16))]
struct Bytes([u8; BLOCKS * disk::BLOCK]);
static RAM: Global<Bytes> = Global::new(Bytes([0; BLOCKS * disk::BLOCK]));
/// A medium that answers a read only the third time, and says once that it has changed.
struct Ram;
static ASKED: Global<u32> = Global::new(0);
static TOLD: Global<bool> = Global::new(false);
impl Medium for Ram {
    fn blocks(&self) -> u32 {
        BLOCKS as u32
    }
    fn writable(&self) -> bool {
        true
    }
    fn ready(&self) -> Result<(), Sense> {
        if TOLD.get() {
            return Ok(());
        }
        TOLD.set(true);
        Err(Sense::CHANGED)
    }
    fn read(&self, block: u32, to: &mut [u8]) -> Read {
        ASKED.set(ASKED.get() + 1);
        if ASKED.get() % 3 != 0 {
            return Read::NotYet;
        }
        let at = block as usize * disk::BLOCK;
        RAM.with(|r| to.copy_from_slice(&r.0[at..at + to.len()]));
        Read::Done
    }
    fn write(&self, block: u32, from: &[u8]) -> Result<(), Sense> {
        let at = block as usize * disk::BLOCK;
        RAM.with(|r| r.0[at..at + from.len()].copy_from_slice(from));
        Ok(())
    }
}
static MEDIUM: Ram = Ram;

fn main_loop(ms: u32, mut until: impl FnMut() -> bool) {
    let end = time::Deadline::after_ms(ms);
    while !end.passed() && !until() {
        service::main()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    usb::start();
    main_loop(500, || false);
    println!("connected {}, high speed {}", usb::connected(), usb::high_speed());
    RAM.with(|r| (r.0[510], r.0[511]) = (0x55, 0xaa));
    let medium: &dyn Medium = match sd::start() {
        Ok(sectors) => {
            println!("card of {sectors} sectors");
            &disk::CARD
        }
        Err(_) => &MEDIUM,
    };
    disk::start(medium);
    main_loop(3000, disk::ejected);
    main_loop(300, || false);
    println!("disk: ejected {}, {:?}", disk::ejected(), disk::counts());
    usb::start();
    main_loop(1000, || false);
    println!("connected {}: done", usb::connected());
    console::flush();
    end::to_loader();
    0
}
