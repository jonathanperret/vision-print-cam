//! Images for the emulator and from it, for jt5295/examples/card/check.py: `FAT_IMAGE=FILE cargo test --test image -- --ignored make_fat32`, or `read`.
mod common;
use common::*;
use std::path::PathBuf;

fn path() -> PathBuf {
    std::env::var("FAT_IMAGE").expect("FAT_IMAGE").into()
}
#[test]
#[ignore]
fn make_fat32() {
    make(Kind::Fat32, 8, 70000, 8192).save(&path());
}
#[test]
#[ignore]
fn make_exfat() {
    make(Kind::ExFat, 64, 4000, 2048).save(&path());
}
/// Checks it, and says what is in it.
#[test]
#[ignore]
fn read() {
    for (name, bytes) in check(&Image::load(&path()), false).unwrap() {
        println!("{name} {}", bytes.map_or("/".into(), |b| b.len().to_string()));
    }
}
