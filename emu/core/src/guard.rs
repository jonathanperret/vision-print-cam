//! Writes that could damage the camera, refused whoever makes them: the emulator does not carry the write out, says which rule it
//! breaks and stops. Programs only; the stock firmware is not judged. `--no-guard` turns it off, `--allow-flash-writes` only the flash rule.
//!
//! The rules look at the state of the pins, not at the program's source files. Pins: AGENTS.md, `re/printer/photo-print.md`.
//! A rule judges changes, so a program may inherit any state. Switching heat, supply or motor off is never refused.
use crate::{elog, Emu, Host, RUNNING, STOP_REFUSED};

const PA9: u32 = 0x200; // bank A: print head strobe, heats while high
const PB6: u32 = 0x040; // bank B: print head and motor supply
const PE15: u32 = 0x8000; // bank E: role unknown
/// The motor's phases by bank: PA3, PD0, PE10 and PE11.
const MOTOR: [u32; 5] = [0x008, 0, 0, 0x001, 0xc00];
/// The programs' longest pulse is 200 us (PST_STROBE_UNITS_MAX); seen once a millisecond.
const STROBE_MAX_PS: u64 = 1_000_000_000;
/// The programs switch the supply off after 18 s at most (PST_SUPPLY_CAP_MS).
const SUPPLY_MAX_PS: u64 = 20_000_000_000_000;
/// With `long_print` the supply may stay on as long as there are pulses, this far apart at most. The longest feed
/// (200 lines) takes 2.7 s.
const IDLE_MAX_PS: u64 = 3_000_000_000_000;

#[derive(Clone, Copy)]
pub struct Guard {
    pub on: bool,
    pub flash_writes: bool,
    /// Judge the writes of a start from the flash too (for an image of ours).
    pub judge_boot: bool,
    /// The program prints for longer than any page takes: IDLE_MAX_PS in the place of SUPPLY_MAX_PS.
    pub long_print: bool,
    /// When the last pulse began, or the supply was raised.
    pulse: u64,
    /// When the program itself raised the strobe and the supply; None: low, or high since before the program.
    strobe: Option<u64>,
    supply: Option<u64>,
}
impl Default for Guard {
    fn default() -> Self {
        Guard { on: true, flash_writes: false, judge_boot: false, long_print: false, pulse: 0, strobe: None, supply: None }
    }
}

impl<H: Host> Emu<H> {
    fn refuse(&mut self, why: &str) {
        elog!(self, "REFUSED: {}", why);
        self.stop_reason = STOP_REFUSED;
    }
    /// Before every register write. True: refused, not to be carried out.
    pub(crate) fn guard_write(&mut self, s: u32, v: u32) -> bool {
        // pin registers are base + 4 * bank; 0x8340..0x837c are the pin mux fields
        if !(0x8000..0x8400).contains(&s) || (0x8340..0x8380).contains(&s) || !self.guard.on || self.stock.is_some() && !self.guard.judge_boot {
            return false;
        }
        let (kind, bank) = (s & !0x3f, (s >> 2 & 15) as usize);
        let old = self.sprv[s as usize];
        let rise = v & !old;
        let (strobe, supply) = (self.sprv[0x8000] & PA9 != 0, self.sprv[0x8004] & PB6 != 0);
        let level = kind == 0x8000;
        let pull_up = kind == 0x8080 || kind == 0x81c0; // pull-up, force-high: other ways to raise a pin
        let why = match bank {
            0 if level && rise & PA9 != 0 && !supply => "PA9 (print head strobe) raised while PB6 (its supply) is off",
            0 if pull_up && rise & PA9 != 0 => "PA9 (print head strobe) pulled up or forced high",
            1 if level && rise & PB6 != 0 && strobe => "PB6 (print head supply) switched on while PA9 (strobe) is high: the head would heat at once",
            1 if pull_up && rise & PB6 != 0 => "PB6 (print head supply) pulled up or forced high",
            4 if (old ^ v) & PE15 != 0 => "PE15 changed: its role is unknown",
            0..=4 if level && rise & MOTOR[bank] != 0 && !supply => "a motor phase (PA3, PD0, PE10, PE11) raised while PB6 (the supply) is off",
            0..=4 if pull_up && rise & MOTOR[bank] != 0 => "a motor phase (PA3, PD0, PE10, PE11) pulled up or forced high",
            _ => {
                let now = self.now_ps();
                if level && bank == 0 && (old ^ v) & PA9 != 0 {
                    self.guard.strobe = (v & PA9 != 0).then_some(now);
                    self.guard.pulse = now;
                }
                if level && bank == 1 && (old ^ v) & PB6 != 0 {
                    self.guard.supply = (v & PB6 != 0).then_some(now);
                    self.guard.pulse = now;
                }
                return false;
            }
        };
        elog!(self, "register {}: {:08x} -> {:08x}", crate::regnames::Label(s), old, v);
        self.refuse(why);
        true
    }
    /// Once a slice (1 ms): heat or supply left on.
    pub(crate) fn guard_poll(&mut self) {
        if !self.guard.on || self.stop_reason != RUNNING {
            return;
        }
        let now = self.now_ps();
        if self.guard.strobe.is_some_and(|t| now - t > STROBE_MAX_PS) {
            self.refuse("PA9 (print head strobe) high for more than 1 ms: the head overheats");
        } else if self.guard.long_print {
            if self.guard.supply.is_some() && now - self.guard.pulse > IDLE_MAX_PS {
                self.refuse("PB6 (print head supply) left on for more than 3 s without a pulse");
            }
        } else if self.guard.supply.is_some_and(|t| now - t > SUPPLY_MAX_PS) {
            self.refuse("PB6 (print head supply) on for more than 20 s");
        }
    }
    /// Before a flash erase or program takes effect. True: refused. The camera application's settings are let through (rust-sdk/jt5295/src/saved.rs).
    pub(crate) fn guard_flash(&mut self) -> bool {
        if (0x1f_a000..0x1f_c000).contains(&self.flash_address) || !self.guard.on || self.guard.flash_writes || self.stock.is_some() && !self.guard.judge_boot {
            return false;
        }
        if self.stop_reason == RUNNING {
            self.refuse("a write to the SPI flash, which survives power-off (--allow-flash-writes lets it through)");
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::{stock, Emu, Host, RUNNING, STOP_REFUSED};
    use alloc::{boxed::Box, vec};
    struct Silent;
    impl Host for Silent {
        fn log(&mut self, _: u64, _: u32, _: core::fmt::Arguments) {}
        fn uart_line(&mut self, _: u64, _: &[u8]) {}
        fn audio(&mut self, _: &[i16], _: u32) {}
    }
    /// Starts from `state`, makes the writes, then waits `ms`, longer waits mostly left out: whether it was refused, and the last register's value.
    fn after(state: &[(u16, u32)], writes: &[(u32, u32)], ms: u32) -> (bool, u32) {
        let mut e = Emu::new(Silent);
        e.watchdog = false;
        e.mem_mut(crate::DDR_BASE, 4).unwrap().fill(0); // l.j to itself
        e.enter(crate::DDR_BASE, 0);
        state.iter().for_each(|&(s, v)| e.spr_poke(s, v));
        writes.iter().for_each(|&(s, v)| e.spr_write(s, v));
        let end = e.now_ps() + ms as u64 * 1_000_000_000;
        while e.stop_reason == RUNNING && e.now_ps() < end {
            e.step_slice();
            if end - e.now_ps().min(end) > 100_000_000_000 {
                e.pass(20_000_000_000);
            }
        }
        (e.stop_reason == STOP_REFUSED, e.spr_peek(writes.last().unwrap().0 as u16))
    }
    #[test]
    fn refuses_what_could_damage_the_camera() {
        for (state, write) in [
            (vec![], (0x8000, 0x200)),               // strobe without supply
            (vec![(0x8004, 0x40)], (0x81c0, 0x200)), // strobe forced high
            (vec![(0x8000, 0x200)], (0x8004, 0x40)), // supply with the strobe high, as the stock firmware leaves it
            (vec![], (0x8084, 0x40)),                // supply pulled up
            (vec![], (0x8000, 0x8)), (vec![], (0x800c, 0x1)), (vec![], (0x8010, 0x400)), (vec![], (0x8010, 0x800)), // motor, no supply
            (vec![(0x8004, 0x40)], (0x81cc, 0x1)), // motor phase forced high
            (vec![], (0x8050, 0x8000)), (vec![(0x8010, 0x8000)], (0x8010, 0)), // PE15, either way
        ] {
            let before = state.iter().find(|w| w.0 as u32 == write.0).map_or(Emu::new(Silent).spr_peek(write.0 as u16), |w| w.1);
            assert_eq!(after(&state, &[write], 0), (true, before), "{state:x?} {write:x?}");
        }
    }
    #[test]
    fn lets_a_print_and_the_way_to_safety_through() {
        let print = [(0x8000, 0), (0x8004, 0x40), (0x8000, 0x8), (0x8000, 0x208), (0x8000, 0x8), (0x800c, 1), (0x800c, 0), (0x8000, 0), (0x8004, 0)];
        assert_eq!(after(&[(0x8000, 0x200)], &print, 5), (false, 0));
        assert_eq!(after(&[(0x8000, 0x208), (0x8004, 0x40)], &[(0x8004, 0)], 5), (false, 0)); // supply off with the strobe still high
        assert_eq!(after(&[(0x8000, 0x200), (0x8004, 0x40)], &[(0x8010, 4)], 30), (false, 4)); // inherited state: not the program's doing
        assert!(!after(&[], &[(0x8344, 0x8000)], 0).0); // a pin mux field, not a pin
    }
    #[test]
    fn heat_and_supply_have_time_limits() {
        assert!(!after(&[(0x8004, 0x40)], &[(0x8000, 0x200), (0x8000, 0)], 10).0);
        assert!(after(&[(0x8004, 0x40)], &[(0x8000, 0x200)], 4).0);
        assert!(!after(&[], &[(0x8004, 0x40)], 19_500).0);
        assert!(after(&[], &[(0x8004, 0x40)], 20_500).0);
    }
    #[test]
    fn flash_writes_need_permission() {
        for (allow, first) in [(false, 0xff), (true, 0x12)] {
            let mut e = Emu::new(Silent);
            e.guard.flash_writes = allow;
            e.load_flash(&vec![0xff; crate::FLASH_SIZE as usize]);
            for command in [&[0x06u32][..], &[0x02, 0, 0, 0, 0x12]] {
                e.spr_write(0x9000, 0x4000); // deselect: the next byte is a command
                e.flash_count = 0;
                e.spr_write(0x9000, 0);
                command.iter().for_each(|&b| { e.flash_byte(b); });
            }
            assert_eq!(e.flash_image().unwrap().0[0], first);
            assert_eq!(e.stop_reason == STOP_REFUSED, !allow);
        }
    }
    #[test]
    fn the_stock_firmware_is_not_judged() {
        let mut e = Emu::new(Silent);
        e.stock = Some(Box::new(stock::Stock::default()));
        e.spr_write(0x8000, 0x200);
        assert_eq!(e.stop_reason, RUNNING);
    }
}
