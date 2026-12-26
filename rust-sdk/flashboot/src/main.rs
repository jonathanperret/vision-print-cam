//! What the camera runs from its flash before our program. It keeps the camera on, takes the program from the flash while the screen starts,
//! checks it and enters it. It never writes the flash.
//!
//! How it gets here (tools/flash_image.py): the BootROM loads the 113 KB of the flash from 0x2200 on to 0x02000000, which were the start of the
//! stock application and now hold this program, and the stock bootstrap enters 0x02000418, where a jump leads to the first instructions here.
//! They copy the rest to 0x02380000 and enter it.
//!
//! What happens then depends on how the camera was started:
//!   POWER held       the eye opens and a ring fills while the key stays down; let go before the ring is full, the camera goes back to sleep
//!   the cable        the eye opens by itself. BACK held: the BootROM's USB loader, for a program that does not start
//!   a reset          likewise
//!   the alarm        nothing is shown, the program starts as soon as it is there
//! A program that is missing or damaged leads to the USB loader too.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]
#![forbid(unsafe_op_in_unsafe_fn)]

mod load;

use jt5295::{
    battery, cold, console, end,
    global::Global,
    keys::{self, Key},
    lcd, pmic, println, rt, service, spr, time,
};
use load::Loading;

// The rehearsal is launched over USB with a stack in on-chip RAM, where [`end::to_loader`] has nothing to correct. So it first does as the stock
// bootstrap does at power-on (0x340): the page of the BootROM's stack to 0x1e6c, the pointer in its first word, then its own stack at the top
// of the RAM chip.
#[cfg(feature = "from-ram")]
core::arch::global_asm!(
    ".nodelay",
    ".section .prologue, \"ax\"",
    "l.andi r5, r1, 0xff00",
    "l.ori r6, r0, 0x1e6c",
    "l.addi r8, r0, 64",
    "1: l.lwz r7, 0(r5)",
    "l.sw 0(r6), r7",
    "l.addi r5, r5, 4",
    "l.addi r6, r6, 4",
    "l.addi r8, r8, -1",
    "l.sfnei r8, 0",
    "l.bf 1b",
    "l.nop",
    "l.addi r7, r1, -4",
    "l.sw 0x1e6c(r0), r7",
    "l.movhi r1, 0x023f",
    "l.ori r1, r1, 0xfffc",
);

// The first instructions: they copy the rest to where it is linked, from the two places where the BootROM has put it (flashboot.ld), and enter it.
// No stack. The data cache is written back as in jt5295's `_start`, which does the rest.
core::arch::global_asm!(
    ".nodelay",
    ".section .prologue, \"ax\"",
    "l.movhi r4, hi(__first)",
    "l.ori r4, r4, lo(__first)",
    "l.movhi r8, hi(__first_end)",
    "l.ori r8, r8, lo(__first_end)",
    "l.movhi r5, hi(__blob)",
    "l.ori r5, r5, lo(__blob)",
    "l.movhi r6, hi(__blob_end)",
    "l.ori r6, r6, lo(__blob_end)",
    "1: l.lwz r7, 0(r4)",
    "l.sw 0(r5), r7",
    "l.addi r4, r4, 4",
    "l.addi r5, r5, 4",
    "l.sfeq r5, r6",
    "l.bf 4f",
    "l.nop",
    "l.sfne r4, r8",
    "l.bf 1b",
    "l.nop",
    "l.movhi r4, hi(__second)",
    "l.ori r4, r4, lo(__second)",
    "l.j 1b",
    "l.nop",
    "4: l.ori r3, r0, 0x1800",
    "l.mfspr r4, r3, 0",
    "l.andi r4, r4, 1",
    "l.sfeqi r4, 0",
    "l.bf 3f",
    "l.nop",
    "l.movhi r5, 0x0200",
    "l.movhi r6, 0x0240",
    "l.addi r8, r0, 255",
    "2: l.mtspr r0, r8, 0x181c",
    "l.mtspr r0, r5, 0x180c",
    "l.mtspr r0, r8, 0x181c",
    "l.mtspr r0, r5, 0x1814",
    "l.addi r5, r5, 4096",
    "l.sfne r5, r6",
    "l.bf 2b",
    "l.nop",
    // the instruction cache off and emptied: what was just copied is code
    "3: l.ori r3, r0, 0x2000",
    "l.mfspr r4, r3, 0",
    "l.andi r4, r4, 0xfffe",
    "l.mtspr r3, r4, 0",
    "l.mtspr r3, r0, 8",
    "l.nop",
    "l.nop",
    "l.movhi r3, hi(_start)",
    "l.ori r3, r3, lo(_start)",
    "l.jr r3",
    "l.nop",
);

// The way out of this program, to the program (r3 = entry, r4 = stack, r5 and r6 = what r7 and r8 get): all of the RAM
// written back and invalidated, then both caches off, as the BootROM's loader and the stock bootstrap leave them. What was loaded is still in the data
// cache, and the instruction cache must not run anything older.
core::arch::global_asm!(
    ".nodelay",
    ".section .text.enter, \"ax\"",
    ".global enter",
    ".type enter, @function",
    "enter:",
    "l.movhi r11, 0x0200",
    "l.movhi r13, 0x0240",
    "l.addi r15, r0, 255",
    "1: l.mtspr r0, r15, 0x181c",
    "l.mtspr r0, r11, 0x180c",
    "l.mtspr r0, r15, 0x181c",
    "l.mtspr r0, r11, 0x1814",
    "l.addi r11, r11, 4096",
    "l.sfne r11, r13",
    "l.bf 1b",
    "l.nop",
    "l.addi r11, r0, 0x1800",
    "l.mfspr r13, r11, 0",
    "l.andi r13, r13, 0xfffe",
    "l.mtspr r11, r13, 0",
    "l.addi r11, r0, 0x2000",
    "l.mfspr r13, r11, 0",
    "l.andi r13, r13, 0xfffe",
    "l.mtspr r11, r13, 0",
    // emptied too (SPR 0x2008), now that it is off: off and on alone would keep the old code
    "l.mtspr r11, r0, 8",
    "l.nop",
    "l.nop",
    "l.ori r1, r4, 0",
    "l.ori r7, r5, 0",
    "l.ori r8, r6, 0",
    "l.movhi r9, 0x0010",
    "l.ori r9, r9, 0x385c",
    "l.jr r3",
    "l.nop",
);
unsafe extern "C" {
    /// # Safety
    /// A program is loaded at `entry`, and every device of ours is put away.
    fn enter(entry: u32, stack: u32, r7: u32, r8: u32) -> !;
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("FLASHBOOT: {info}");
    loader()
}

fn loader() -> ! {
    println!("FLASHBOOT: to the USB loader");
    end::to_loader();
    // Only if a card could not be closed, and none was opened.
    loop {}
}

/// How long POWER is held, from the start of this program; it has been down for a moment by then.
const HOLD: u32 = time::ms(1000);
/// Without a finger on POWER the eye opens in this time.
const WAKE: u32 = time::ms(350);
const JUMP: u32 = time::ms(160);
const SLEEP: u32 = time::ms(300);

/// Which key is down: three readings alike, 5 ms apart, since the ladder passes other keys' values while it changes.
#[derive(Clone, Copy)]
struct Finger {
    next: u32,
    last: Option<Key>,
    times: u32,
    down: Option<Key>,
    /// POWER has been let go since the start.
    let_go: bool,
    /// BACK has been seen.
    back: bool,
}
static FINGER: Global<Finger> = Global::new(Finger { next: 0, last: None, times: 0, down: None, let_go: false, back: false });

fn feel() {
    let now = time::ticks();
    if (now.wrapping_sub(FINGER.with(|f| f.next)) as i32) < 0 {
        return;
    }
    let key = keys::read_ladder().and_then(Key::from_ladder);
    FINGER.with(|f| {
        f.next = now.wrapping_add(time::ms(5));
        f.times = if key == f.last { f.times + 1 } else { 1 };
        f.last = key;
        if f.times >= 3 {
            f.down = key;
            f.let_go |= key != Some(Key::Power);
            f.back |= key == Some(Key::Back);
        }
    })
}
fn wait(ms: u32) {
    time::delay_ms(ms)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Start {
    /// A finger is on POWER.
    Held,
    /// It was, and is gone already.
    Touched,
    /// The cable.
    Alone,
    /// The camera was on: a reset, such as a program's end can be, with POWER perhaps still held. No face.
    Again,
    Alarm,
}

/// An alarm is set in the PMIC's clock (apx/src/alarm.rs).
fn alarm_set() -> bool {
    let mut marker = [0; 4];
    pmic::command(&[0x52, 4], &mut marker).is_none() || marker == *b"RTCA"
}
fn how() -> Start {
    while FINGER.with(|f| f.times) < 3 {
        wait(1);
    }
    let ram = cfg!(feature = "from-ram");
    if !ram && !cold::switched_on() {
        Start::Again
    } else if FINGER.with(|f| f.down) == Some(Key::Power) {
        Start::Held
    } else if cold::alarm_at_start() && alarm_set() {
        // the chip's bit alone does not tell: it has been found set with no alarm (on the camera, started from the RAM)
        Start::Alarm
    } else if !ram && !battery::external_power() && !alarm_set() {
        // (with an alarm set it may be what switched the camera on: that the bit always shows it is not known)
        Start::Touched
    } else {
        Start::Alone
    }
}

// ------------------------------------------------------------------ the face

#[repr(C, align(32))]
struct Pictures([splash::Pixels; 3]);
/// One is drawn while another is sent; the third is the face without its eye. Below this program, above the one it loads (flashboot.ld).
#[unsafe(link_section = ".pictures")]
static mut PICTURES: Pictures = Pictures([[0; splash::WIDTH * splash::HEIGHT]; 3]);
static PALETTE: [u32; 256] = {
    let (mut palette, mut n) = ([0; 256], 0);
    while n < 256 {
        let [r, g, b] = splash::colour(n as u8);
        palette[n] = lcd::colour(r, g, b);
        n += 1;
    }
    palette
};

struct Face {
    next: usize,
    shown: u32,
    /// The face is drawn, and which of the two pictures have it in its usual size.
    ready: bool,
    usual: [bool; 2],
    /// The time that drawing the last picture took.
    drawing: u32,
}
impl Face {
    fn show(&mut self, look: &splash::Look) {
        const ORDER: splash::Order = splash::Order::Panel;
        // SAFETY: the picture before this one may still be on its way to the screen; this is the other.
        let [one, two, face] = unsafe { &mut (*&raw mut PICTURES).0 };
        let start = time::ticks();
        if !self.ready {
            splash::draw_face(face, ORDER, 256);
            one.copy_from_slice(face);
            two.copy_from_slice(face);
            self.ready = true;
        }
        let px = if self.next == 0 { one } else { two };
        if look.size == 256 && self.usual[self.next] {
            splash::redraw(px, face, ORDER, look);
        } else {
            splash::draw(px, ORDER, look);
        }
        self.usual[self.next] = look.size == 256;
        self.drawing = time::ticks().wrapping_sub(start);
        while lcd::state() == lcd::State::Busy {
            service::poll();
        }
        lcd::set_order(lcd::Order::Panel);
        if self.shown == 1 {
            lcd::set_te_sync(true); // measures the panel's period, a tenth of a second: once something is on the screen
        }
        // SAFETY: `px` is not touched before the picture after the next, which waits for this one.
        if unsafe { lcd::send_colours_untorn(0, 0, splash::HEIGHT as u32, splash::WIDTH as u32, px.as_ptr(), &PALETTE) } {
            self.shown += 1;
        }
        self.next ^= 1;
    }
    /// `look` of 0 to 256 in `ticks`. False, at once, when `on` says so.
    fn play(&mut self, ticks: u32, look: impl Fn(i32) -> splash::Look, on: impl Fn() -> bool) -> bool {
        let start = time::ticks();
        loop {
            if !on() {
                return false;
            }
            let t = (time::ticks().wrapping_sub(start) * 256 / ticks.max(1)).min(256) as i32;
            self.show(&look(t));
            if t == 256 {
                return true;
            }
        }
    }
}

/// Off again, as if nothing had happened.
fn off() -> ! {
    println!("FLASHBOOT: POWER let go: off, ticks {}", time::ticks());
    lcd::backlight(false);
    end::power_off();
    loop {}
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // jt5295's start has switched the supplies on already, before anything else, and noted whether the clock's alarm was pending, which that
    // clears: the program is told in r8, the PMIC's control word with that bit as it was.
    let power = spr::read(0x88e0) & !(2 | rt::SCREEN_LIT) | if cold::alarm_at_start() { 2 } else { 0 };
    let supplies = pmic::enable_supplies();
    console::init();
    if cfg!(feature = "from-ram") {
        println!("FLASHBOOT: rehearsal, the program is read from the RAM");
    }
    println!("FLASHBOOT: supplies {}, ticks {}", if supplies.is_some() { "on" } else { "NOT answering" }, time::ticks());
    // From here on the program comes in and the keys are watched during every wait.
    Loading::start();
    service::on_poll(load::step);
    service::on_poll(feel);
    let start = how();
    println!("FLASHBOOT: started by {start:?}, ticks {}", time::ticks());
    if start == Start::Touched {
        off()
    }
    let mut face = Face { next: 0, shown: 0, ready: false, usual: [true; 2], drawing: 0 };
    let lit = !matches!(start, Start::Alarm | Start::Again) && lcd::start_quickly();
    let (held, let_go, back) = (start == Start::Held, || FINGER.with(|f| f.let_go), || FINGER.with(|f| f.back));
    if lit {
        println!("FLASHBOOT: screen, ticks {}", time::ticks());
        // the ring starts empty with the first picture and is full when the key has been down long enough
        let ticks = if held { HOLD.saturating_sub(time::ticks()).max(WAKE) } else { WAKE };
        let reached = core::cell::Cell::new(0);
        let look = |t| {
            reached.set(t);
            splash::Look { ring: held.then_some(t), ..splash::waking(t) }
        };
        if !face.play(ticks, look, || if held { !let_go() } else { !back() }) && held {
            let from = reached.get();
            face.play(SLEEP, |t| splash::waking(from * (256 - t) >> 8), || true);
            off()
        }
    } else if held {
        while time::ticks() < HOLD {
            wait(1);
            if let_go() {
                off()
            }
        }
    }
    println!("FLASHBOOT: awake, {} pictures, {} ticks to draw one, ticks {}", face.shown, face.drawing, time::ticks());
    while !Loading::over() && !back() {
        wait(1);
    }
    if back() {
        println!("FLASHBOOT: BACK held");
        loader()
    }
    match Loading::result() {
        Ok(entry) => {
            if lit {
                face.play(JUMP, if held { splash::jump } else { |_| splash::AWAKE }, || true);
                // the last picture has to be whole on the screen
                while lcd::state() == lcd::State::Busy {
                    service::poll();
                }
                lcd::stay_lit();
            }
            // the sensors' supply has had its time when the program starts, however quickly it was loaded
            cold::sensors_ready();
            println!("FLASHBOOT: to the program, entry {entry:08x}, ticks {}", time::ticks());
            let lit = lit && lcd::state() == lcd::State::Ready;
            // The UART, the flash's pins, the ADC, the exception slots, the watchdog, as they were.
            end::stop_at_once();
            jt5295::watchdog::stop();
            // SAFETY: loaded and checked just now. r7 = 'SPIB': from the flash. r8: the PMIC's control word as it was before anything
            // here wrote to it, and whether the face is on the screen.
            unsafe { enter(entry, rt::loader_stack(), rt::FROM_FLASH, power | if lit { rt::SCREEN_LIT } else { 0 }) }
        }
        Err(why) => {
            println!("FLASHBOOT: {why}");
            loader()
        }
    }
}
