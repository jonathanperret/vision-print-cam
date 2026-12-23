#!/bin/bash
# Publish the web emulator to GitHub Pages (branch gh-pages of origin). THIS PUBLISHES: run it without asking unless something is in doubt
# (third-party content, a licence, personal data), then ask the owner first (owner, 2026-12-21; as for a push, AGENTS.md).
#
# What goes up: the page, the WebAssembly module, the Pocket Dimensional 1000 and Sunday Drive images (rust-sdk/pd1000, rust-sdk/drive, when copied), our DOOM image for the camera (manifest and segments, GPL v2,
# source in the DOOM submodule's branch vision-211646), and the Rust example image (rust-sdk/example) when it was built. The DOOM image contains the E1M1 and intro music scores and the
# instrument table taken from the shareware DOOM data.
# The workflow .github/workflows/pages.yml does the same on every push to main (see assemble-site.sh), except that it carries the DOOM image,
# the printer test image and camera.png over from gh-pages; this script is how those change. Its push replaces the branch (force).
# What does not go up: the game's data file. The published page fetches the upstream project's own trimmed E1M1 WAD
# from GitHub at a pinned commit.
set -eu
cd "$(dirname "$0")"
./build-web.sh >/dev/null
./copy-assets.sh >/dev/null
out=$(mktemp -d)
./assemble-site.sh "$out"
remote=$(git -C .. remote get-url origin)
git -C "$out" init -q -b gh-pages
git -C "$out" add -A
git -C "$out" -c user.name="$(git config user.name)" -c user.email="$(git config user.email)" commit -q -m "Web emulator, built from $(git -C .. rev-parse --short HEAD)"
git -C "$out" push -q -f "$remote" gh-pages
echo "pushed gh-pages from $out"
