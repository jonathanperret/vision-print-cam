// Compiles the original C (from PD_UPSTREAM, a checkout of the game) into a static library for the check.
use std::{env, path::PathBuf, process::Command};
fn main() {
    let upstream = PathBuf::from(env::var("PD_UPSTREAM").expect("set PD_UPSTREAM to a checkout of juliendorra/pocket-dimensional-1000"));
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj = out.join("ref.o");
    let ok = Command::new(env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=c11", "-O2", "-fwrapv", "-c", "ref.c", "-o"])
        .arg(&obj)
        .arg(format!("-I{}", upstream.join("core").display()))
        .status()
        .expect("cc");
    assert!(ok.success(), "compiling the original C failed");
    let lib = out.join("libref.a");
    let _ = std::fs::remove_file(&lib);
    assert!(Command::new("ar").arg("rcs").arg(&lib).arg(&obj).status().unwrap().success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ref");
    println!("cargo:rerun-if-changed=ref.c");
    println!("cargo:rerun-if-env-changed=PD_UPSTREAM");
    println!("cargo:rerun-if-changed={}", upstream.join("core").display());
}
