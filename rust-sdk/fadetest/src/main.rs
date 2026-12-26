//! The face comes up out of the dark in four ways in turn, as many bars at the top left as the way's number:
//! 1 at once, 2 the picture's colours, 3 the backlight's bit switched at 50 Hz, 4 both. UP and DOWN: how long it takes. POWER held 2 s ends.
#![no_std]
#![no_main]
#[path = "../../apx/src/exit.rs"]
mod exit;

use jt5295::{console, end, global::Global, keys::{self, Key}, lcd, pmic, println, service, time, usb};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("RUST PANIC: {info}");
    loop {
        service::main()
    }
}

#[repr(C, align(32))]
struct Picture(splash::Pixels);
static mut PICTURE: Picture = Picture([0; splash::WIDTH * splash::HEIGHT]);

const LENGTHS: [u32; 4] = [150, 300, 600, 1200];
const PERIOD: u32 = time::ms(20);

const COLOURS: [[u8; 3]; 256] = {
    let (mut all, mut n) = ([[0; 3]; 256], 0);
    while n < 256 {
        all[n] = splash::colour(n as u8);
        n += 1;
    }
    all
};
fn palette(light: u32) -> [u32; 256] {
    static ALL: [[u8; 3]; 256] = COLOURS;
    core::array::from_fn(|n| {
        let c = ALL[n].map(|v| (v as u32 * light >> 8) as u8);
        lcd::colour(c[0], c[1], c[2])
    })
}
fn bit(on: bool) {
    let _ = pmic::update(0x54, 0x40, if on { 0x40 } else { 0 });
}

/// The backlight's fade: when it began and how long it takes; what the bit is now; how often it was switched, and the longest time between two looks.
#[derive(Clone, Copy)]
struct Fade {
    start: u32,
    length: u32,
    on: bool,
    running: bool,
    switched: u32,
    last: u32,
    gap: u32,
}
static FADE: Global<Fade> = Global::new(Fade { start: 0, length: 0, on: false, running: false, switched: 0, last: 0, gap: 0 });
/// The light shines on for 10 ms after the bit is cleared: the bit set for 0 to 10 of the 20 ms gives half to all of the light.
fn step() {
    FADE.with(|f| {
        if !f.running {
            return;
        }
        let now = time::ticks();
        f.gap = f.gap.max(now.wrapping_sub(f.last));
        f.last = now;
        let since = now.wrapping_sub(f.start);
        let on = since >= f.length || since % PERIOD < (PERIOD / 2 * since / f.length).max(16);
        if on != f.on {
            bit(on);
            f.on = on;
            f.switched += 1;
        }
        f.running = since < f.length;
    })
}

fn send(colours: &[u32; 256]) {
    while lcd::state() == lcd::State::Busy {
        service::poll();
    }
    // SAFETY: the picture is written only while nothing is being sent.
    unsafe { lcd::send_colours_untorn(0, 0, splash::HEIGHT as u32, splash::WIDTH as u32, (&raw const PICTURE).cast(), colours) };
}
fn sent() {
    while lcd::state() == lcd::State::Busy {
        service::poll();
    }
}

struct Hands {
    power: Option<u32>,
    length: usize,
}
impl Hands {
    fn wait(&mut self, ms: u32) {
        let end = time::Deadline::after_ms(ms);
        while !end.passed() {
            service::main();
            while let Some(e) = keys::next_event() {
                match e.key {
                    Key::Up if e.pressed => self.length = (self.length + 1).min(LENGTHS.len() - 1),
                    Key::Down if e.pressed => self.length = self.length.saturating_sub(1),
                    Key::Power => self.power = e.pressed.then_some(e.ticks),
                    _ => {}
                }
            }
            if self.power.is_some_and(|since| time::ticks().wrapping_sub(since) >= time::ms(2000)) {
                exit::to_launcher();
                bit(false);
                keys::wait_for_release();
                end::power_off();
                self.power = None;
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    usb::start();
    keys::start();
    println!("FADETEST: screen {}", lcd::start());
    lcd::set_order(lcd::Order::Panel);
    service::on_poll(step);
    // SAFETY: nothing is being sent yet.
    let px = unsafe { &mut (*&raw mut PICTURE).0 };
    send(&palette(0));
    sent();
    lcd::set_te_sync(true);
    let mut hands = Hands { power: None, length: 0 };
    loop {
        for way in 1..=4u32 {
            bit(false);
            hands.wait(900);
            let length = time::ms(LENGTHS[hands.length]);
            let (colours, light) = (way & 1 == 0, way >= 3);
            splash::draw(px, splash::Order::Panel, &splash::AWAKE);
            // columns of 240, the one on the right first: a bar is 8 columns of 30
            for bar in 0..way as usize {
                for x in 12 + bar * 16..20 + bar * 16 {
                    px[(splash::WIDTH - 1 - x) * splash::HEIGHT..][12..42].fill(4);
                }
            }
            send(&palette(if colours { 64 } else { 256 }));
            sent();
            let start = time::ticks();
            FADE.with(|f| *f = Fade { start, length: if light { length } else { 1 }, on: false, running: true, switched: 0, last: start, gap: 0 });
            step();
            let mut pictures = 1;
            while colours {
                let since = time::ticks().wrapping_sub(start);
                send(&palette((64 + 192 * since / length).min(256)));
                pictures += 1;
                if since >= length {
                    break;
                }
            }
            hands.wait(1500);
            let f = FADE.get();
            println!("FADETEST: way {way}, {} ms, {pictures} pictures, {} switches, longest gap {} ticks", LENGTHS[hands.length], f.switched, f.gap);
        }
    }
}
