//! Linked where no program has anything (receiver.ld).
fn main() {
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{here}/receiver.ld");
    println!("cargo:rerun-if-changed=receiver.ld");
}
