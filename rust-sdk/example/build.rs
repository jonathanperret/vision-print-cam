// Passes the compiler's version line to the program (printed on the UART at start).
use std::process::Command;
fn main() {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let out = Command::new(rustc).arg("--version").output().expect("rustc --version");
    let text = String::from_utf8_lossy(&out.stdout);
    let short = text.split_whitespace().nth(1).unwrap_or("?").to_string();
    println!("cargo:rustc-env=RUSTC_VERSION_TEXT={short}");
}
