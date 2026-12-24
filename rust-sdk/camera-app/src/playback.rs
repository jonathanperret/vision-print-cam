//! The Play back page: the card's photos and films, the newest first, with any JPEG in `/PHOTO` and AVI file in `/VIDEO`
//! whatever made it. The keys are the stock firmware's: DOWN older, UP newer, SHUTTER prints a photo and plays a film (SHUTTER
//! pauses it, BACK stops it), M deletes after asking, BACK leaves. PRINT prints too (stock switches the printing setting there).
use crate::font::{SMALL, TEXT};
use crate::lang::Texts;
use crate::photo::{Photography, card_trouble};
use crate::settings::{Settings, VOLUME_MAX};
use crate::store::{Item, Store};
use crate::ui::{self, Canvas, Icon, Planes, Style};
use alloc::{borrow::Cow, format, vec::Vec};
use apx::{
    Board, Key,
    avi::{PlayState, Player},
    jpeg::{Picture, Rect},
    println,
    time::Instant,
};

pub struct Playback {
    picture: Picture,
    /// The files, the oldest first, and the one shown.
    files: Vec<Item>,
    at: usize,
    /// The question before a deletion is up: whether OK is chosen.
    asking: Option<bool>,
    message: Option<(Cow<'static, str>, Instant)>,
    /// Why there is no list.
    failed: Option<&'static str>,
}

impl Playback {
    pub fn new() -> Playback {
        Playback { picture: Picture::take().unwrap(), files: Vec::new(), at: 0, asking: None, message: None, failed: None }
    }

    pub fn open(&mut self, s: &Settings, store: &mut Store) {
        (self.asking, self.message, self.failed) = (None, None, None);
        match store.files() {
            Ok(files) => self.files = files,
            Err(e) => {
                println!("camera: play back: {e:?}");
                self.files = Vec::new();
                self.failed = Some(card_trouble(s.lang.text(), e));
            }
        }
        println!("camera: play back: {} files", self.files.len());
        self.at = self.files.len().saturating_sub(1);
    }

    /// Whether the message's time is over, and the page to be drawn again.
    pub fn expired(&mut self) -> bool {
        let over = self.message.as_ref().is_some_and(|m| m.1.ms_since() > 2500);
        if over {
            self.message = None;
        }
        over
    }

    fn say(&mut self, text: impl Into<Cow<'static, str>>) {
        let text = text.into();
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
        let n = self.files.len();
        match key {
            Key::Back => return false,
            _ if n == 0 => {}
            Key::Down => self.at = (self.at + n - 1) % n,
            Key::Up => self.at = (self.at + 1) % n,
            Key::M => self.asking = Some(false),
            Key::Shutter if self.files[self.at].film => self.play(board, s, store),
            Key::Shutter | Key::Print if !self.files[self.at].film => self.print(board, s, store, photography),
            _ => {}
        }
        true
    }

    fn delete(&mut self, t: &'static Texts, store: &mut Store) {
        let name = &self.files[self.at].name;
        match store.remove(&self.files[self.at]) {
            Ok(()) => {
                println!("camera: {name} deleted");
                self.files.remove(self.at);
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
        if let Err(e) = store.decode_page(&self.files[self.at].name, photography.page()) {
            println!("camera: not printed: {e}");
            return self.say(t.card_error);
        }
        match photography.print_picture(board, s, &mut self.picture) {
            Some(failure) => self.say(failure),
            None => photography.printed(),
        }
    }

    /// The photo, or the first picture of the film, into the screen's picture.
    fn decode(&mut self, store: &mut Store) -> bool {
        let item = &self.files[self.at];
        let result = if item.film { first_picture(item, store, &mut self.picture) } else { store.decode(&item.name, &mut self.picture) };
        match result {
            Ok(()) => true,
            Err(e) => {
                println!("camera: {}: {e}", item.name);
                false
            }
        }
    }

    /// Plays the film to its end, or until BACK.
    fn play(&mut self, board: &mut Board, s: &Settings, store: &mut Store) {
        let t = s.lang.text();
        let path = self.files[self.at].path();
        let Some((card, jpeg)) = store.media() else { return self.say(t.no_card) };
        let mut player = match Player::open(card, &path) {
            Ok(player) => player,
            Err(e) => {
                println!("camera: {path}: {e:?}");
                return self.say(t.card_error);
            }
        };
        player.volume(s.volume as u32 * 100 / VOLUME_MAX as u32);
        println!("camera: playing {path}: {} ms", player.info().ms);
        loop {
            apx::service();
            apx::livedisk::serve(apx::livedisk::TURN, false, false);
            match player.poll(jpeg, &mut self.picture, Rect::SCREEN) {
                Ok(PlayState::Frame) => {
                    board.display.present_picture(&self.picture);
                }
                Ok(PlayState::Waiting | PlayState::Paused) => {}
                Ok(PlayState::Ended) => break,
                Err(e) => {
                    println!("camera: {path}: {e:?}");
                    break;
                }
            }
            let mut stop = false;
            while let Some(event) = board.keys.next_event() {
                match event.key {
                    Key::Shutter if event.pressed => player.pause(!player.paused()),
                    Key::Back if event.pressed => stop = true,
                    _ => {}
                }
            }
            // the computer wants the camera, or its card: the film is closed first
            if stop || apx::usblink::leaving() || apx::usblink::handover_asked() {
                break;
            }
        }
        println!("camera: played to {} ms, {} bad pictures", player.ms(), player.bad());
    }

    /// Draws the page and returns it, to be shown.
    pub fn draw(&mut self, s: &Settings, store: &mut Store, photography: &mut Photography) -> &Picture {
        let t = s.lang.text();
        let shown = !self.files.is_empty() && self.decode(store);
        if !shown {
            self.picture.clear_black();
        }
        let torn = photography.tearing();
        let (luma, chroma) = self.picture.planes_mut_both();
        let d = &mut Planes(luma, chroma);
        if !shown {
            let text = if self.files.is_empty() { self.failed.unwrap_or(t.no_files) } else { t.card_error };
            ui::centred(d, &TEXT, text, 160, 112, Style::Text);
        }
        // a film says which key plays it
        if shown && self.files[self.at].film && self.asking.is_none() {
            d.shade(128, 88, 64, 64);
            ui::icon(d, Icon::Play, 136, 96, 3, Style::Title);
            d.key(apx::keyicon::Icon::Shutter, apx::keyicon::IconSize::Large, 150, 160, Style::Text);
        }
        if !self.files.is_empty() {
            d.shade(0, 0, 320, 22);
            ui::icon(d, Icon::Play, 6, 4, 1, Style::Title);
            ui::text(d, &SMALL, &self.files[self.at].name, 28, 4, Style::Text);
            let place = format!("{}/{}", self.at + 1, self.files.len());
            ui::text(d, &SMALL, &place, 314 - ui::width(&SMALL, &place), 4, Style::Text);
        }
        if let Some((text, _)) = &self.message {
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

fn first_picture(item: &Item, store: &mut Store, picture: &mut Picture) -> Result<(), &'static str> {
    let (card, jpeg) = store.media().ok_or("no card")?;
    let mut player = Player::open(card, &item.path()).map_err(|_| "not a film this camera plays")?;
    player.volume(0);
    let from = Instant::now();
    loop {
        apx::service();
        match player.poll(jpeg, picture, Rect::SCREEN) {
            Ok(PlayState::Frame) => return Ok(()),
            Ok(PlayState::Waiting | PlayState::Paused) if from.ms_since() < 1000 => {}
            _ => return Err("no picture"),
        }
    }
}
