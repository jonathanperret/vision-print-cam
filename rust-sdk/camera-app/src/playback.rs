//! The Play back page: the card's photos, the newest first, with any JPEG in `/PHOTO` whatever took it. The keys are the stock
//! firmware's: DOWN older, UP newer, SHUTTER prints, M deletes after asking, BACK leaves. PRINT prints too (stock switches the
//! printing setting there).
use crate::font::{SMALL, TEXT};
use crate::lang::Texts;
use crate::photo::{Photography, card_trouble};
use crate::settings::Settings;
use crate::store::Store;
use crate::ui::{self, Canvas, Icon, Planes, Style};
use alloc::{format, string::String, vec::Vec};
use apx::{Board, Key, jpeg::Picture, println, time::Instant};

pub struct Playback {
    picture: Picture,
    /// The photos, the oldest first, and the one shown.
    names: Vec<String>,
    at: usize,
    /// The question before a deletion is up: whether OK is chosen.
    asking: Option<bool>,
    message: Option<(&'static str, Instant)>,
    /// Why there is no list.
    failed: Option<&'static str>,
}

impl Playback {
    pub fn new() -> Playback {
        Playback { picture: Picture::take().unwrap(), names: Vec::new(), at: 0, asking: None, message: None, failed: None }
    }

    pub fn open(&mut self, s: &Settings, store: &mut Store) {
        (self.asking, self.message, self.failed) = (None, None, None);
        match store.photos() {
            Ok(names) => self.names = names,
            Err(e) => {
                println!("camera: play back: {e:?}");
                self.names = Vec::new();
                self.failed = Some(card_trouble(s.lang.text(), e));
            }
        }
        println!("camera: play back: {} photos", self.names.len());
        self.at = self.names.len().saturating_sub(1);
    }

    /// Whether the message's time is over, and the page to be drawn again.
    pub fn expired(&mut self) -> bool {
        let over = self.message.is_some_and(|m| m.1.ms_since() > 2500);
        if over {
            self.message = None;
        }
        over
    }

    fn say(&mut self, text: &'static str) {
        println!("camera: message: {text}");
        self.message = Some((text, Instant::now()));
    }

    /// `false` to leave the page.
    pub fn key(&mut self, key: Key, board: &mut Board, s: &Settings, store: &mut Store, photography: &mut Photography) -> bool {
        let t = s.lang.text();
        self.message = None;
        if let Some(ok) = self.asking {
            match key {
                Key::Up | Key::Down => self.asking = Some(!ok),
                Key::Shutter => {
                    self.asking = None;
                    if ok {
                        self.delete(t, store);
                    }
                }
                Key::Back | Key::M => self.asking = None,
                _ => {}
            }
            return true;
        }
        let n = self.names.len();
        match key {
            Key::Back => return false,
            _ if n == 0 => {}
            Key::Down => self.at = (self.at + n - 1) % n,
            Key::Up => self.at = (self.at + 1) % n,
            Key::M => self.asking = Some(false),
            Key::Shutter | Key::Print => self.print(board, s, store, photography),
            _ => {}
        }
        true
    }

    fn delete(&mut self, t: &'static Texts, store: &mut Store) {
        let name = &self.names[self.at];
        match store.remove_photo(name) {
            Ok(()) => {
                println!("camera: {name} deleted");
                self.names.remove(self.at);
                // to the next older one
                self.at = self.at.saturating_sub(1);
            }
            Err(e) => {
                println!("camera: {name} not deleted: {e:?}");
                self.say(card_trouble(t, e));
            }
        }
    }

    fn print(&mut self, board: &mut Board, s: &Settings, store: &mut Store, photography: &mut Photography) {
        let t = s.lang.text();
        // the screen's picture without the words on it
        if !self.decode(store) {
            return self.say(t.card_error);
        }
        if let Err(e) = store.decode_page(&self.names[self.at], photography.page()) {
            println!("camera: not printed: {e}");
            return self.say(t.card_error);
        }
        match photography.print_picture(board, s, &mut self.picture) {
            Some(failure) => self.say(failure),
            None => photography.printed(),
        }
    }

    fn decode(&mut self, store: &mut Store) -> bool {
        match store.decode(&self.names[self.at], &mut self.picture) {
            Ok(()) => true,
            Err(e) => {
                println!("camera: {}: {e}", self.names[self.at]);
                false
            }
        }
    }

    /// Draws the page and returns it, to be shown.
    pub fn draw(&mut self, s: &Settings, store: &mut Store, photography: &mut Photography) -> &Picture {
        let t = s.lang.text();
        let shown = !self.names.is_empty() && self.decode(store);
        if !shown {
            self.picture.clear_black();
        }
        let torn = photography.tearing();
        let (luma, chroma) = self.picture.planes_mut_both();
        let d = &mut Planes(luma, chroma);
        if !shown {
            let text = if self.names.is_empty() { self.failed.unwrap_or(t.no_files) } else { t.card_error };
            ui::centred(d, &TEXT, text, 160, 112, Style::Text);
        }
        if !self.names.is_empty() {
            d.shade(0, 0, 320, 22);
            ui::icon(d, Icon::Play, 6, 4, 1, Style::Title);
            ui::text(d, &SMALL, &self.names[self.at], 28, 4, Style::Text);
            let place = format!("{}/{}", self.at + 1, self.names.len());
            ui::text(d, &SMALL, &place, 314 - ui::width(&SMALL, &place), 4, Style::Text);
        }
        if let Some((text, _)) = self.message {
            d.shade(0, 190, 320, 26);
            ui::centred(d, &TEXT, text, 160, 193, Style::Bad);
        }
        if torn {
            crate::photo::tear_off(d);
        }
        if let Some(ok) = self.asking {
            d.shade(60, 60, 200, 120);
            ui::centred(d, &TEXT, t.delete, 160, 70, Style::Text);
            for (i, (choice, chosen)) in [(t.ok, ok), (t.cancel, !ok)].into_iter().enumerate() {
                let y = 104 + 34 * i as i32;
                if chosen {
                    d.rect(68, y - 4, 184, 28, Style::Title);
                }
                ui::centred(d, &TEXT, choice, 160, y, if chosen { Style::Selected } else { Style::Text });
            }
        }
        &self.picture
    }
}
