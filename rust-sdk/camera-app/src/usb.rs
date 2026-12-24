//! The card as a disk of the computer (`apx::usbdisk`).
use crate::{font, lang::Lang, ui, ui::Style};
use apx::{
    Frame,
    card::{Card, CardError},
    usbdisk::{DiskState, UsbDisk},
};

pub struct Disk {
    disk: UsbDisk,
    connected: bool,
}

impl Disk {
    pub fn start(card: Card) -> Result<Disk, CardError> {
        Ok(Disk { disk: UsbDisk::start(card)?, connected: false })
    }
    /// Serves the computer. Says whether the page has to be drawn again, and whether the computer is done with the card.
    pub fn poll(&mut self) -> (bool, bool) {
        let state = self.disk.poll();
        let connected = state == DiskState::Connected;
        let changed = connected != self.connected;
        self.connected = connected;
        (changed, matches!(state, DiskState::Ejected | DiskState::Unplugged))
    }
    /// Blocks the computer has read and written: its traffic.
    pub fn traffic(&self) -> u32 {
        let (read, written, _) = self.disk.counts();
        read.wrapping_add(written)
    }
    pub fn stop(self) -> Result<Card, CardError> {
        self.disk.stop()
    }
    pub fn draw(&self, frame: &mut Frame, lang: Lang) {
        page(frame, lang, self.connected);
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
