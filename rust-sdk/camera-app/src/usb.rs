//! The card lent to the computer, which may then write it (`apx::livedisk`).
use crate::{font, lang::Lang, ui, ui::Style};
use apx::{
    Frame,
    card::{Card, CardError},
    livedisk::{self, Lent},
    println,
    time::Instant,
    usbdisk::DiskState,
    usblink,
};

/// A card lent on the computer's asking comes back after this long without a block read or written.
const LENT_IDLE_MS: u32 = 90_000;

pub struct Disk {
    disk: Lent,
    connected: bool,
    /// The computer asked for it: its traffic so far, and since when there has been none.
    asked: Option<(u32, Instant)>,
}

impl Disk {
    pub fn start(card: Card) -> Result<Disk, CardError> {
        Ok(Disk { disk: livedisk::lend(card)?, connected: false, asked: None })
    }
    /// The computer asked for the card.
    pub fn asked(&mut self) {
        self.asked = Some((self.traffic(), Instant::now()));
    }
    /// Says whether the page has to be drawn again, and whether the computer is done with the card.
    pub fn poll(&mut self) -> (bool, bool) {
        let state = self.disk.state();
        let connected = state == DiskState::Connected;
        let changed = connected != self.connected;
        self.connected = connected;
        let traffic = self.traffic();
        let idle = self.asked.as_mut().is_some_and(|(before, since)| {
            if traffic != *before {
                (*before, *since) = (traffic, Instant::now());
            }
            since.ms_since() >= LENT_IDLE_MS
        });
        if idle {
            println!("camera: the computer has not used the card for {} s: taken back", LENT_IDLE_MS / 1000);
        }
        (changed, idle || usblink::handed_back() || matches!(state, DiskState::Ejected | DiskState::Unplugged))
    }
    /// Blocks the computer has read and written: its traffic.
    fn traffic(&self) -> u32 {
        let (read, written, _) = self.disk.counts();
        read.wrapping_add(written)
    }
    pub fn stop(self) -> Result<Card, CardError> {
        self.disk.stop()
    }
    /// `filmed`: the computer has the camera's picture too.
    pub fn draw(&self, frame: &mut Frame, lang: Lang, filmed: bool) {
        page(frame, lang, self.connected);
        if filmed {
            ui::icon(frame, ui::Icon::Webcam, 288, 8, 1, Style::Bad);
        }
    }
}

pub fn page(frame: &mut Frame, lang: Lang, connected: bool) {
    let t = lang.text();
    ui::clear(frame, 0, 0, 320, 240, Style::Text);
    ui::icon(frame, ui::Icon::Usb, 128, 30, 4, Style::Title);
    ui::centred(frame, &font::TEXT, t.usb_disk, 160, 100, Style::Title);
    let state = if connected { t.usb_connected } else { t.usb_wait };
    ui::centred(frame, &font::TEXT, state, 160, 140, Style::Text);
    ui::centred(frame, &font::TEXT, t.usb_eject, 160, 180, Style::Dim);
    ui::centred(frame, &font::TEXT, t.usb_back, 160, 204, Style::Dim);
}
