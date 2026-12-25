//! The data the two programs carry. The installer's, what it is to write, is made from a flash image by
//! `tools/flash_image.py payload IMAGE FILE` and named by the variable FLASH_PAYLOAD; without it the installer is built empty and says so.
//! The restorer's is the stock flash below the settings, deflated here from dumps/stock-flash.bin.
use std::process::Command;

fn main() {
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let out = std::env::var("OUT_DIR").unwrap();
    println!("cargo:rerun-if-env-changed=FLASH_PAYLOAD");
    let payload = std::env::var("FLASH_PAYLOAD").unwrap_or_default();
    let data = if payload.is_empty() {
        Vec::new()
    } else {
        println!("cargo:rerun-if-changed={payload}");
        std::fs::read(&payload).expect("FLASH_PAYLOAD")
    };
    std::fs::write(format!("{out}/payload.bin"), data).unwrap();
    println!("cargo:rerun-if-changed={here}/../../tools/flash_image.py");
    println!("cargo:rerun-if-changed={here}/../../dumps/stock-flash.bin");
    let made = Command::new("python3").arg(format!("{here}/../../tools/flash_image.py")).arg("stock").arg(format!("{out}/stock.deflate")).status();
    assert!(made.expect("python3").success(), "the stock flash could not be packed");
}
