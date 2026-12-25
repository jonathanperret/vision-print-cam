//! Linked high, out of the way of the program it loads (flashboot.ld).
fn main() {
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{here}/flashboot.ld");
    println!("cargo:rerun-if-changed=flashboot.ld");
}
