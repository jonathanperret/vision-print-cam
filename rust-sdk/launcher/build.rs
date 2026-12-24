//! The kernel is a program of its own, built and linked first; the launcher holds it as it is and knows the addresses of its functions
//! (README.md). vpc, which Cargo runs around rustc (../.cargo/config.toml), does it.
use std::{env, process::Command};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    let vpc = env::var("RUSTC_WRAPPER").expect("built from rust-sdk/launcher, with ../.cargo/config.toml");
    let done = Command::new(vpc).args(["kernel", &out]).status().expect("vpc runs");
    assert!(done.success(), "the kernel is not good");
    let here = env::var("CARGO_MANIFEST_DIR").unwrap();
    for argument in [format!("{out}/kernel-names.ld"), format!("{out}/kernel.o"), format!("-T{here}/launcher.ld")] {
        println!("cargo:rustc-link-arg-bins={argument}");
    }
    for source in ["build.rs", "launcher.ld", "kernel/src", "kernel/Cargo.toml", "kernel/kernel.ld", "../jt5295/src", "../or1k-appotech-none.json", "../.cargo/config.toml"] {
        println!("cargo:rerun-if-changed={source}");
    }
    println!("cargo:rerun-if-changed={}", env::var("RUSTC_WRAPPER").unwrap());
}
