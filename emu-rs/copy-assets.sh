#!/bin/bash
# Copy the DOOM image (manifest and segments) and the WAD from the build outputs into web/assets/, and the Rust
# example image into web/assets/rust/ when it has been built, where the
# page fetches them. web/assets/ is git-ignored: the WAD is id Software's. For the stock firmware (?prog=stock),
# the flash dump and the BootROM, from ../dumps.
set -eu
cd "$(dirname "$0")"
root=..
build="$root/Action_Digital_Kids_Camera_DOOM/firmware/build/vision-211646"
wad="$root/Action_Digital_Kids_Camera_DOOM/wad/doom1_e1m1.wad"
mkdir -p web/assets
# The local DOOM build if there is one, else the committed image (doom/image, which is what the published page always takes).
[ -f "$build/doom.manifest.json" ] || build="$root/doom/image"
cp "$build/doom.manifest.json" web/assets/
# the segment files the manifest names
for f in $(python3 -c 'import json,sys; print(" ".join(s["file"] for s in json.load(open(sys.argv[1]))["segments"]))' "$build/doom.manifest.json"); do
    cp "$build/$f" web/assets/
done
# the WAD, for the local page only
if [ -f "$wad" ]; then cp "$wad" web/assets/doom1_e1m1.wad; else echo "no $wad (submodule not fetched): WAD not copied" >&2; fi
# The Rust example image (rust-sdk/example), if its build output is there: into web/assets/rust/. RUST_IMAGE_DIR
# names another folder holding hello-rust.manifest.json and its segments (e.g. the workflow's "hello-rust" artifact).
rust="${RUST_IMAGE_DIR:-$root/rust-sdk/example/build}"
if [ -f "$rust/hello-rust.manifest.json" ]; then
    mkdir -p web/assets/rust
    cp "$rust/hello-rust.manifest.json" web/assets/rust/
    for f in $(python3 -c 'import json,sys; print(" ".join(s["file"] for s in json.load(open(sys.argv[1]))["segments"]))' "$rust/hello-rust.manifest.json"); do
        cp "$rust/$f" web/assets/rust/
    done
    ls -l web/assets/rust
fi
ls -l web/assets

# The larger Rust program (rust-sdk/demo, vpc-demo), if its build output is there: into web/assets/rust-demo/.
demo="${RUST_DEMO_DIR:-$root/rust-sdk/demo/build}"
if [ -f "$demo/vpc-demo.manifest.json" ]; then
    mkdir -p web/assets/rust-demo
    cp "$demo/vpc-demo.manifest.json" web/assets/rust-demo/
    for f in $(python3 -c 'import json,sys; print(" ".join(s["file"] for s in json.load(open(sys.argv[1]))["segments"]))' "$demo/vpc-demo.manifest.json"); do
        cp "$demo/$f" web/assets/rust-demo/
    done
    ls -l web/assets/rust-demo
fi

# Pocket Dimensional 1000 (../rust-sdk/pd1000), its committed build: into web/assets/pd1000/ (?prog=pd1000).
pd="$root/rust-sdk/pd1000/build"
if [ -f "$pd/pd1000.manifest.json" ]; then
    mkdir -p web/assets/pd1000
    cp "$pd/pd1000.manifest.json" web/assets/pd1000/
    for f in $(python3 -c 'import json,sys; print(" ".join(s["file"] for s in json.load(open(sys.argv[1]))["segments"]))' "$pd/pd1000.manifest.json"); do
        cp "$pd/$f" web/assets/pd1000/
    done
    ls -l web/assets/pd1000
fi

# Sunday Drive (../rust-sdk/drive), its committed build: into web/assets/drive/ (?prog=drive).
dr="$root/rust-sdk/drive/build"
if [ -f "$dr/drive.manifest.json" ]; then
    mkdir -p web/assets/drive
    cp "$dr/drive.manifest.json" web/assets/drive/
    for f in $(python3 -c 'import json,sys; print(" ".join(s["file"] for s in json.load(open(sys.argv[1]))["segments"]))' "$dr/drive.manifest.json"); do
        cp "$dr/$f" web/assets/drive/
    done
    ls -l web/assets/drive
fi

# The stock firmware (?prog=stock): this camera's flash dump and BootROM.
mkdir -p web/assets/stock
cp "$root/dumps/stock-flash.bin" "$root/dumps/bootrom.bin" web/assets/stock/
ls -l web/assets/stock
