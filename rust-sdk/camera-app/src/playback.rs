//! The Play back page: the card's photos and films, the newest first, with any JPEG in `/PHOTO` and AVI file in `/VIDEO`
//! whatever made it. DOWN older, UP newer, SHUTTER plays a film (SHUTTER pauses it, BACK stops it; UP forward and DOWN back, 5 s
//! a press, held running faster and faster), PRINT prints a photo, M deletes after asking, BACK leaves. The stock firmware's keys, but for two: there SHUTTER also prints a photo, which the owner
//! did not expect, and PRINT switches the printing setting.
use crate::font::{SMALL, TEXT};
use crate::lang::Texts;
use crate::photo::{Photography, card_trouble};
use crate::settings::{Settings, VOLUME_MAX};
use crate::store::{Item, Store};
use crate::ui::{self, Canvas, Icon, Planes, Style};
use alloc::{borrow::Cow, format, vec::Vec};
use apx::{
    Board, Key,
    avi::{AviError, PlayState, Player},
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
            Key::Print if !self.files[self.at].film => self.print(board, s, store, photography),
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
        if let Err(why) = self.decode(store, t) {
            return self.say(why);
        }
        if let Err(e) = store.decode_page(&self.files[self.at].name, photography.page()) {
            println!("camera: not printed: {e}");
            return self.say(t.card_error);
        }
        if s.new_year {
            let taken = store.taken(&self.files[self.at].name);
            crate::newyear::footer(photography.page(), s, taken);
        }
        match photography.print_picture(board, s, &mut self.picture) {
            Some(failure) => self.say(failure),
            None => photography.printed(),
        }
    }

    /// The photo, or the first picture of the film, into the screen's picture. `Err`: what to say instead.
    fn decode(&mut self, store: &mut Store, t: &'static Texts) -> Result<(), &'static str> {
        let item = &self.files[self.at];
        if item.film {
            return first_picture(item, store, &mut self.picture, t).inspect_err(|why| println!("camera: {}: {why}", item.name));
        }
        store.decode(&item.name, &mut self.picture).map_err(|e| {
            println!("camera: {}: {e}", item.name);
            t.card_error
        })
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
                return self.say(film_trouble(t, e));
            }
        };
        player.volume(s.volume as u32 * 100 / VOLUME_MAX as u32);
                // UP or DOWN held: the key, where to, since when, when it last moved, and whether the film was paused
        let mut scrub: Option<(Key, u32, Instant, Instant, bool)> = None;
        // when the bar was last asked for
        let mut bar = None::<Instant>;
        let length = player.length_ms().unwrap_or(0);
        println!("camera: playing {path}: {} ms, {length} ms long", player.info().ms);
        loop {
            apx::service();
            apx::livedisk::serve(apx::livedisk::TURN, false, false);
            match player.poll(jpeg, &mut self.picture, Rect::SCREEN) {
                Ok(PlayState::Frame) => {
                    if scrub.is_some() || player.paused() || bar.is_some_and(|b| b.ms_since() < 2000) {
                        position(&mut self.picture, player.ms(), length);
                    }
                    board.display.present_picture(&self.picture);
                }
                Ok(PlayState::Waiting | PlayState::Paused) => {}
                Ok(PlayState::Ended) => break,
                Err(e) => {
                    println!("camera: {path}: {e:?}");
                    break;
                }
            }
            let (mut stop, mut released, mut to) = (false, false, None);
            while let Some(event) = board.keys.next_event() {
                match event.key {
                    Key::Shutter if event.pressed && scrub.is_none() => {
                        player.pause(!player.paused());
                        if player.paused() {
                            position(&mut self.picture, player.ms(), length);
                            board.display.present_picture(&self.picture);
                        }
                        bar = None;
                    }
                    Key::Up | Key::Down if event.pressed && scrub.is_none() => {
                        let paused = player.paused();
                        player.pause(true);
                        let at = player.ms();
                        let jump = if event.key == Key::Up { at.saturating_add(JUMP_MS).min(length) } else { at.saturating_sub(JUMP_MS) };
                        scrub = Some((event.key, jump, Instant::now(), Instant::now(), paused));
                        to = Some(jump);
                    }
                    Key::Back if event.pressed => stop = true,
                    key if !event.pressed => released |= scrub.is_some_and(|s| s.0 == key),
                    _ => {}
                }
            }
            // the computer wants the camera, or its card: the film is closed first
            if stop || apx::usblink::leaving() || apx::usblink::handover_asked() {
                break;
            }
            if let Some((key, target, since, moved, paused)) = &mut scrub {
                if released {
                    let paused = *paused;
                    player.pause(paused);
                    println!("camera: film at {} ms{}", player.ms(), if paused { ", paused" } else { "" });
                    bar = Some(Instant::now());
                    scrub = None;
                } else if since.ms_since() >= HOLD_MS && moved.ms_since() >= STEP_MS && to.is_none() {
                    // faster the longer it is held
                    let speed = (4 + (since.ms_since() - HOLD_MS) / 100).min(40);
                    let step = (moved.ms_since() * speed).min(10_000);
                    let next = if *key == Key::Up { target.saturating_add(step).min(length) } else { target.saturating_sub(step) };
                    *moved = Instant::now();
                    if next != *target {
                        *target = next;
                        to = Some(next);
                    }
                } else if since.ms_since() < HOLD_MS {
                    *moved = Instant::now();
                }
            }
            // the next turn's `poll` shows the picture there
            if let Some(ms) = to
                && let Err(e) = player.seek(ms)
            {
                println!("camera: {path}: {e:?}");
            }
        }
        println!("camera: played to {} ms, {} bad pictures", player.ms(), player.bad());
    }

    /// The newest photo of the card, decoded: its brightness, 320 x 240. For the alarm's ticket.
    pub fn newest_photo(&mut self, store: &mut Store) -> Option<&[u8]> {
        let name = store.files().ok()?.into_iter().rev().find(|i| !i.film)?.name;
        if let Err(e) = store.decode(&name, &mut self.picture) {
            println!("camera: {name} not decoded: {e}");
            return None;
        }
        Some(self.picture.planes_mut_both().0)
    }

    /// Draws the page and returns it, to be shown.
    pub fn draw(&mut self, s: &Settings, store: &mut Store, photography: &mut Photography) -> &Picture {
        let t = s.lang.text();
        let shown = if self.files.is_empty() { Err(self.failed.unwrap_or(t.no_files)) } else { self.decode(store, t) };
        if shown.is_err() {
            self.picture.clear_black();
        }
        let torn = photography.tearing();
        let (luma, chroma) = self.picture.planes_mut_both();
        let d = &mut Planes(luma, chroma);
        if let Err(text) = shown {
            ui::centred(d, &TEXT, text, 160, 112, Style::Text);
        }
        // a film says which key plays it
        if shown.is_ok() && self.files[self.at].film && self.asking.is_none() {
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

/// How far a short press of UP or DOWN goes, and how long one is.
const JUMP_MS: u32 = 5000;
const HOLD_MS: u32 = 500;
/// The time between two steps of a held key, at least.
const STEP_MS: u32 = 100;

/// Where the film is, at the foot of the picture, between the keys that move it.
fn position(picture: &mut Picture, at: u32, length: u32) {
    let (luma, chroma) = picture.planes_mut_both();
    let d = &mut Planes(luma, chroma);
    d.shade(0, 212, 320, 28);
    d.key(apx::keyicon::Icon::Down, apx::keyicon::IconSize::Small, 6, 218, Style::Text);
    d.key(apx::keyicon::Icon::Up, apx::keyicon::IconSize::Small, 298, 218, Style::Text);
    let time = |ms: u32| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
    let (now, all) = (time(at), time(length));
    ui::text(d, &SMALL, &now, 28, 217, Style::Text);
    ui::text(d, &SMALL, &all, 292 - ui::width(&SMALL, &all), 217, Style::Text);
    let (x, w) = (78, 164);
    d.rect(x, 225, w, 2, Style::Text);
    let done = (at.min(length) as u64 * w as u64 / length.max(1) as u64) as i32;
    d.rect(x, 223, done, 6, Style::Title);
}

/// Only a card that did not answer is a card error: a film can be empty (a recording cut off before its first picture) or not one.
fn film_trouble(t: &'static Texts, e: AviError) -> &'static str {
    match e {
        AviError::Card(e) => card_trouble(t, e),
        _ => t.film_bad,
    }
}

fn first_picture(item: &Item, store: &mut Store, picture: &mut Picture, t: &'static Texts) -> Result<(), &'static str> {
    let (card, jpeg) = store.media().ok_or(t.no_card)?;
    let mut player = Player::open(card, &item.path()).map_err(|e| film_trouble(t, e))?;
    player.without_sound();
    let from = Instant::now();
    loop {
        apx::service();
        match player.poll(jpeg, picture, Rect::SCREEN) {
            Ok(PlayState::Frame) => return Ok(()),
            Ok(PlayState::Waiting | PlayState::Paused) if from.ms_since() < 1000 => {}
            Ok(PlayState::Ended) if player.bad() == 0 => return Err(t.film_empty),
            Ok(_) => return Err(t.film_bad),
            Err(e) => return Err(film_trouble(t, e)),
        }
    }
}
