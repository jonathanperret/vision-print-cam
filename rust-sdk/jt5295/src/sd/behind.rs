//! Writes that do not make the program wait: the sectors are copied into a queue, first in, first out, and go to the card a step at each
//! [`crate::service::poll`]. A card may be busy for hundreds of milliseconds after a sector (347 ms measured while filming).
//!
//! The order on the card is that of the calls, so what a power cut leaves is the same as without the queue, only older.
use super::*;

/// 3 ms: a card busy for longer may be so for hundreds.
const SHORT: u32 = SECOND / 330;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The oldest sector is still to be sent.
    Idle,
    /// It is on its way to the card.
    Data,
    /// The card has it, and is busy.
    Busy,
}

pub struct Queue {
    /// The program's buffer, as it was given.
    given: (*mut u8, usize),
    /// `room` sectors, then their numbers.
    data: *mut u8,
    numbers: *mut u32,
    room: usize,
    first: usize,
    pub count: usize,
    phase: Phase,
    since: u32,
    /// What the controller said when the last sector had gone.
    status: u32,
    failures: u32,
    /// When the last [`Queue::poll`] ended.
    left: u32,
}

impl Queue {
    pub const NONE: Queue = Queue {
        given: (null_mut(), 0),
        data: null_mut(),
        numbers: null_mut(),
        room: 0,
        first: 0,
        count: 0,
        phase: Phase::Idle,
        since: 0,
        status: 0,
        failures: 0,
        left: 0,
    };

    /// Another buffer; the queue is empty. The former one, if there was one.
    pub fn replace(&mut self, buffer: Option<&'static mut [u8]>) -> Option<&'static mut [u8]> {
        let (at, len) = self.given;
        *self = Queue::NONE;
        if let Some(b) = buffer {
            self.given = (b.as_mut_ptr(), b.len());
            let skip = b.as_ptr().align_offset(cache::LINE).min(b.len());
            self.room = (b.len() - skip) / 516;
            self.data = self.given.0.wrapping_add(skip);
            self.numbers = self.data.wrapping_add(self.room * 512) as *mut u32;
        }
        // SAFETY: it was given whole, and nothing here points to it any more.
        (!at.is_null()).then(|| unsafe { core::slice::from_raw_parts_mut(at, len) })
    }
    pub fn on(&self) -> bool {
        self.room != 0
    }

    /// The place of the `n`th sector, from the oldest.
    fn place(&self, n: usize) -> *mut u8 {
        self.data.wrapping_add((self.first + n) % self.room * 512)
    }
    fn number(&self, n: usize) -> u32 {
        unsafe { *self.numbers.add((self.first + n) % self.room) }
    }
    fn newest(&self, sector: u32) -> Option<*const u8> {
        (0..self.count).rev().find(|n| self.number(*n) == sector).map(|n| self.place(n) as *const u8)
    }

    fn give_up(&mut self, card: &mut Card) {
        (self.count, self.phase, self.failures) = (0, Phase::Idle, 0);
        card.lost = true;
    }

    /// Goes on with the oldest sector. True: there is more to do at once; false: the card must be waited for, or the queue is empty.
    fn step(&mut self, card: &mut Card) -> bool {
        if self.count == 0 {
            return false;
        }
        match self.advance(card) {
            Ok(on) => on,
            Err(_) => {
                let (status, now) = (get::<CONTROL>(), time::ticks());
                let (phase, waited) = (core::mem::replace(&mut self.phase, Phase::Idle), now.wrapping_sub(self.since));
                self.failures += 1;
                if self.failures == 1 {
                    crate::println!(
                        "sd: sector {} not written: {phase:?} for {waited} ticks, status {:08x} now {status:08x}, CMD{} said {:08x}, {} waiting",
                        self.number(0), self.status, card.last.0, card.last.1, self.count
                    );
                }
                let result = if !card.ready || card.protected { Err(Error::Io) } else { card.again(self.failures) };
                if result.is_err() || self.failures == 1 {
                    let ms = time::ticks().wrapping_sub(now) * 1000 / time::HZ;
                    crate::println!("sd: {} after {ms} ms, try {}", if result.is_ok() { "ready again" } else { "given up" }, self.failures);
                }
                if result.is_err() {
                    self.give_up(card);
                }
                true
            }
        }
    }
    fn advance(&mut self, card: &mut Card) -> Result<bool, Error> {
        let waited = time::ticks().wrapping_sub(self.since);
        match self.phase {
            Phase::Idle => {
                if !card.ready {
                    return Err(Error::NoCard);
                }
                let sector = self.number(0);
                if sector >= card.sectors - 1 {
                    // the card's last sector is written alone
                    card.send(sector, self.place(0), false)?;
                    self.done(card);
                    return Ok(true);
                }
                let done = !matches!(card.open, Open::Stopping | Open::Ending) || card.ended()?;
                match card.open {
                    Open::Writing if card.next == sector => {}
                    Open::Writing => {
                        // The end of that writing, without waiting for the card's programming.
                        card.end_soon();
                        return Ok(false);
                    }
                    _ if !done => return Ok(false),
                    _ => {
                        card.close()?;
                        card.command(25, card.place(sector))?;
                        card.open = Open::Writing;
                    }
                }
                Card::transmit(self.place(0));
                (self.phase, self.since) = (Phase::Data, time::ticks());
                Ok(false)
            }
            Phase::Data => {
                let status = get::<CONTROL>();
                if status & DATA_DONE == 0 {
                    return if waited > SECOND / 2 { Err(Error::Io) } else { Ok(false) };
                }
                self.status = status;
                Card::acknowledge(DATA_DONE);
                Card::taken(status)?;
                let sector = self.number(0);
                (card.next, card.write_end, card.since) = (sector + 1, sector + 2, time::ticks());
                set::<CONTROL>(2);
                (self.phase, self.since) = (Phase::Busy, time::ticks());
                Ok(true)
            }
            Phase::Busy => {
                if get::<CONTROL>() & CARD_READY == 0 {
                    return if waited > 2 * SECOND { Err(Error::Io) } else { Ok(false) };
                }
                clear::<CONTROL>(2);
                self.done(card);
                Ok(true)
            }
        }
    }
    fn done(&mut self, card: &mut Card) {
        self.first = (self.first + 1) % self.room;
        (self.count, self.phase, self.failures) = (self.count - 1, Phase::Idle, 0);
        // the 50 ms after which an open writing is ended count from here
        card.since = time::ticks();
    }

    /// Now and then. What takes a fraction of a millisecond is waited for if this is called rarely, up to a third of the
    /// time since the last call, or as long as that when the queue is more than half full. A card that is busy for longer is left alone.
    pub fn poll(&mut self, card: &mut Card) {
        if self.count == 0 {
            return card.poll();
        }
        let start = time::ticks();
        let gap = start.wrapping_sub(self.left);
        let most = if self.count * 2 > self.room { gap.min(SECOND / 100) } else { (gap / 3).min(SECOND / 330) };
        while self.count != 0 {
            if self.step(card) {
                continue;
            }
            let now = time::ticks();
            let short = match self.phase {
                Phase::Data => true,
                Phase::Busy => now.wrapping_sub(self.since) < SHORT,
                Phase::Idle => matches!(card.open, Open::Stopping | Open::Ending) && now.wrapping_sub(card.since) < SHORT,
            };
            if !short || now.wrapping_sub(start) >= most {
                break;
            }
        }
        self.left = time::ticks();
    }

    /// Waits until at most `most` sectors are left and none is half-way.
    fn wait(&mut self, card: &mut Card, most: usize) {
        while self.count > most || self.phase != Phase::Idle {
            if !self.step(card) {
                card.served();
            }
        }
    }
    /// Everything to the card. What fails is told by [`Card::sync`].
    pub fn empty(&mut self, card: &mut Card) {
        self.wait(card, 0);
    }

    pub fn write(&mut self, card: &mut Card, first: u32, from: &[u8]) -> Result<(), Error> {
        let count = (from.len() / 512) as u32;
        if card.ready && (first >= card.sectors || count > card.sectors - first) {
            return Err(Error::Range);
        }
        for (n, block) in from.chunks_exact(512).enumerate() {
            if self.count == self.room {
                self.wait(card, self.room - 1);
            }
            if card.lost || card.protected {
                return Err(Error::Io);
            }
            if !card.ready {
                return Err(Error::NoCard);
            }
            let to = self.place(self.count);
            // SAFETY: a free place of the queue.
            unsafe {
                copy_nonoverlapping(block.as_ptr(), to, 512);
                *self.numbers.add((self.first + self.count) % self.room) = first + n as u32;
            }
            cache::clean(to as u32, 512);
            self.count += 1;
        }
        Ok(())
    }

    /// Reads what the card will hold.
    pub fn read(&mut self, card: &mut Card, first: u32, to: &mut [u8]) -> Result<(), Error> {
        let mut missing = to.is_empty();
        for (n, block) in to.chunks_exact_mut(512).enumerate() {
            match self.newest(first + n as u32) {
                Some(from) => unsafe { copy_nonoverlapping(from, block.as_mut_ptr(), 512) },
                None => {
                    missing = true;
                    break;
                }
            }
        }
        if !missing {
            return Ok(());
        }
        if self.phase != Phase::Idle {
            self.wait(card, self.count);
        }
        unsafe { card.read_to(first, (to.len() / 512) as u32, to.as_mut_ptr())? };
        for (n, block) in to.chunks_exact_mut(512).enumerate() {
            if let Some(from) = self.newest(first + n as u32) {
                unsafe { copy_nonoverlapping(from, block.as_mut_ptr(), 512) };
            }
        }
        Ok(())
    }
}
