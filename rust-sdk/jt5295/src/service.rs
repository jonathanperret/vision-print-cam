//! What runs behind the program: each driver adds its own functions when it starts, so a program holds only the drivers it uses.
//! All are plain functions called one after the other; adding one twice changes nothing.
use crate::{global::Global, watchdog};

const MOST: usize = 24;
struct List([Option<fn()>; MOST]);
impl List {
    const NEW: Global<List> = Global::new(List([None; MOST]));
}
fn add(list: &Global<List>, f: fn()) {
    list.with(|l| {
        for place in &mut l.0 {
            match place {
                Some(there) if *there as usize == f as usize => return,
                None => return *place = Some(f),
                _ => {}
            }
        }
        panic!("service: too many functions");
    })
}
fn run(list: &'static Global<List>, last_first: bool) {
    for i in 0..MOST {
        let i = if last_first { MOST - 1 - i } else { i };
        if let Some(f) = list.with(|l| l.0[i]) {
            f()
        }
    }
}

static POLL: Global<List> = List::NEW;
static WAITING: Global<List> = List::NEW;
static STOP: Global<List> = List::NEW;
static MAIN: Global<List> = List::NEW;
static STOP_LAST: Global<List> = List::NEW;
static CLOSE: Global<Option<fn() -> bool>> = Global::new(None);

/// `f` is called by every [`poll`]: every few milliseconds, also while a driver waits. It must be short and never wait itself.
pub fn on_poll(f: fn()) {
    add(&POLL, f)
}
/// `f` is called besides by the waits of 1 ms or more ([`crate::time::delay_ms`]): the USB link, which must be served meanwhile.
pub fn on_waiting(f: fn()) {
    add(&WAITING, f)
}
/// `f` is called by [`main`] only, never from inside a wait: for what must not fall in the middle of a driver's work.
pub fn on_main(f: fn()) {
    add(&MAIN, f)
}
/// `f` puts a device back as the BootROM and the launcher expect it, when the program ends. The device started last goes first.
pub fn on_stop(f: fn()) {
    add(&STOP, f)
}
/// As [`on_stop`], for what [`stop_devices`] leaves running: the USB link, the card and the log. [`stop`] runs these after the others.
pub fn on_stop_last(f: fn()) {
    add(&STOP_LAST, f)
}
/// `f` closes the card's file system before the program ends. False: it could not, and the program does not end.
pub fn on_close(f: fn() -> bool) {
    CLOSE.set(Some(f))
}

/// Feeds the watchdog and serves the drivers.
pub fn poll() {
    watchdog::poll();
    run(&POLL, false);
}
pub fn waiting() {
    run(&WAITING, false);
}
/// Everything, for a program's main loop.
pub fn main() {
    poll();
    waiting();
    run(&MAIN, false);
}
/// Everything written to the card. False if that failed.
pub fn close() -> bool {
    CLOSE.get().is_none_or(|f| f())
}
/// Puts every device back but the USB link, the card and the log: for a camera that is to look off while a computer goes on using it.
/// Nothing but the keys may be used afterwards, and the program must not go back to what it was doing.
pub fn stop_devices() {
    run(&STOP, true);
}
pub fn stop() {
    stop_devices();
    run(&STOP_LAST, true);
}
