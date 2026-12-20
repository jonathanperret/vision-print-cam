#!/bin/bash
# Copy the DOOM image (manifest and segments) and the WAD from the build outputs into web/assets/, where the
# page fetches them. web/assets/ is git-ignored: the WAD is id Software's. Nothing else is copied: the page does
# not use the flash dump or the BootROM.
set -eu
cd "$(dirname "$0")"
root=..
build="$root/Action_Digital_Kids_Camera_DOOM/firmware/build/vision-211646"
wad="$root/Action_Digital_Kids_Camera_DOOM/wad/doom1_e1m1.wad"
mkdir -p web/assets
cp "$build/doom.manifest.json" web/assets/
# the segment files the manifest names
for f in $(python3 -c 'import json,sys; print(" ".join(s["file"] for s in json.load(open(sys.argv[1]))["segments"]))' "$build/doom.manifest.json"); do
    cp "$build/$f" web/assets/
done
cp "$wad" web/assets/doom1_e1m1.wad
ls -l web/assets
