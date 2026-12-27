//! The application carries the kernel as it is (../kernel), to start the programs of its Applications page: vpc builds it.
use std::{env, process::Command};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    let vpc = env::var("RUSTC_WRAPPER").expect("built from rust-sdk/camera-app, with ../.cargo/config.toml");
    let done = Command::new(vpc).args(["kernel", &out]).status().expect("vpc runs");
    assert!(done.success(), "the kernel is not good");
    println!("cargo:rustc-link-arg-bins={out}/kernel-names.ld");
    for source in ["build.rs", "../kernel/src", "../kernel/Cargo.toml", "../kernel/kernel.ld", "../jt5295/src", "../or1k-appotech-none.json", "../.cargo/config.toml"] {
        println!("cargo:rerun-if-changed={source}");
    }
    println!("cargo:rerun-if-changed={}", env::var("RUSTC_WRAPPER").unwrap());
}
