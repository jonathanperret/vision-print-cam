//! The live picture on the screen; SHUTTER takes a photo and saves it on the card, `/PHOTO001.JPG` and up. M changes lens.
//! POWER held two seconds ends the program. Features of `apx`: `camera`, `jpeg`, `card`.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::{format, string::String};
use apx::{
    Board, Key,
    camera::{Camera, Lens, PHOTO_HEIGHT, PHOTO_WIDTH, Photo},
    card::{Card, CardError, Mode},
    jpeg::Jpeg,
    println,
};

/// Under the first name that is free.
fn save(photo: &Photo, jpeg: &mut Jpeg) -> Result<String, CardError> {
    let card = Card::mount()?;
    let path = (1..).map(|n| format!("/PHOTO{n:03}.JPG")).find(|path| !card.exists(path)).unwrap_or_default();
    let quality = 90;
    match jpeg.encode_photo(photo.luma(), photo.chroma(), PHOTO_WIDTH, PHOTO_HEIGHT, quality, None) {
        Ok(data) => {
            let mut file = card.open_with(&path, Mode::CreateNew)?;
            file.write(data)?;
            file.close()?;
        }
        Err(e) => println!("photo: {}", e.text()),
    }
    card.unmount()?; // it can be taken out from here on
    Ok(path)
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut camera = Camera::take().expect("one camera");
    let mut jpeg = Jpeg::take().expect("one codec");
    if let Err(e) = camera.start(Lens::Front) {
        println!("photo: no picture: {e:?}");
    }

    while !board.quit_asked() {
        apx::service();
        if let Some(picture) = camera.poll() {
            board.display.present_live(&picture);
        }
        while let Some(event) = board.keys.next_event() {
            let done = match event.key {
                Key::Shutter if event.pressed => {
                    match camera.take_photo() {
                        Ok(photo) => println!("photo: saved: {:?}", save(&photo, &mut jpeg)),
                        Err(e) => println!("photo: not taken: {e:?}"),
                    }
                    camera.resume() // the live picture stops for a photo
                }
                Key::M if event.pressed => camera.start(camera.lens().other()),
                _ => Ok(()),
            };
            if let Err(e) = done {
                println!("photo: no picture: {e:?}");
            }
        }
    }
    apx::exit()
}
