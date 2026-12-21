#!/bin/bash
# Publish the web emulator to GitHub Pages (branch gh-pages of origin). THIS PUBLISHES: run it without asking unless something is in doubt
# (third-party content, a licence, personal data), then ask the owner first (owner, 2026-12-21; as for a push, AGENTS.md).
#
# What goes up: the page, the WebAssembly module, the Pocket Dimensional 1000 image (rust-sdk/pd1000, when copied), our DOOM image for the camera (manifest and segments, GPL v2,
# source in the DOOM submodule's branch vision-211646), and the Rust example image (rust-sdk/example) when it was built. The DOOM image contains the E1M1 and intro music scores and the
# instrument table taken from the shareware DOOM data.
# What does not go up: the game's data file. The published page fetches the upstream project's own trimmed E1M1 WAD
# from GitHub at a pinned commit.
set -eu
cd "$(dirname "$0")"
WAD_URL="https://raw.githubusercontent.com/matu6968/Action_Digital_Kids_Camera_DOOM/c3c8668/wad/doom1_e1m1.wad"
./build-web.sh >/dev/null
./copy-assets.sh >/dev/null
out=$(mktemp -d)
cp web/index.html web/style.css web/app.js web/vpc.js web/audio-worklet.js web/vpc.wasm "$out/"
# the camera picture (from the Pocket Dimensional 1000 mock-up, published on the owner's say); without it the page draws its own frame
[ -f web/camera.png ] && cp web/camera.png "$out/"
mkdir "$out/assets"
cp web/assets/doom.manifest.json web/assets/doom.segment*.bin "$out/assets/"
# the Rust example image (rust-sdk/example), when copy-assets.sh found it; without it the page says it is missing
if [ -f web/assets/rust/hello-rust.manifest.json ]; then
    mkdir "$out/assets/rust"
    cp web/assets/rust/hello-rust.manifest.json web/assets/rust/hello-rust.segment*.bin "$out/assets/rust/"
fi
# the larger Rust program (rust-sdk/demo), when copy-assets.sh found it
if [ -f web/assets/rust-demo/vpc-demo.manifest.json ]; then
    mkdir "$out/assets/rust-demo"
    cp web/assets/rust-demo/vpc-demo.manifest.json web/assets/rust-demo/vpc-demo.segment*.bin "$out/assets/rust-demo/"
fi
# the printer test image (printer4, ?prog=printer4), when copy-assets.sh found it
if [ -f web/assets/printer4/printer4.manifest.json ]; then
    mkdir "$out/assets/printer4"
    cp web/assets/printer4/printer4.manifest.json web/assets/printer4/printer4.segment*.bin "$out/assets/printer4/"
fi
# Pocket Dimensional 1000 (rust-sdk/pd1000, ?prog=pd1000), when copy-assets.sh found it
if [ -f web/assets/pd1000/pd1000.manifest.json ]; then
    mkdir "$out/assets/pd1000"
    cp web/assets/pd1000/pd1000.manifest.json web/assets/pd1000/pd1000.segment*.bin "$out/assets/pd1000/"
fi
python3 - "$out" "$WAD_URL" <<'P'
import sys, pathlib
out, wad = pathlib.Path(sys.argv[1]), sys.argv[2]
app = out / 'app.js'; s = app.read_text()
old = 'const WAD_URL = "assets/doom1_e1m1.wad"'
assert old in s; app.write_text(s.replace(old, f'const WAD_URL = "{wad}"'))
page = out / 'index.html'; s = page.read_text()
note = ('<p class="about" style="max-width:60em;margin:1.5em auto;font-size:.85em;opacity:.8;line-height:1.5">'
        'An emulator of the Vision print camera 211646 (a kids\' camera with a thermal printer) running, unmodified, the DOOM image '
        'we load into the real camera\'s RAM. Source, notes and the real thing: '
        '<a href="https://github.com/jonathanperret/vision-print-cam">github.com/jonathanperret/vision-print-cam</a>. '
        'The engine is GBADoom by doomhack, ported to this camera family by matu6968 (GPL v2). '
        'DOOM and its shareware data are &copy; id Software; the data file is fetched from the upstream port\'s repository. '
        'The menu also runs two no_std Rust programs (rust-sdk/ in the same repository) linked with the camera\'s C SDK: a small example, and a demo with a fire effect, 3D shapes, a little game with sound and a key tester. The "Printer test" entry runs the image that made the camera\'s first print, and shows the paper coming out (the paper and print head are emulator models). '
        '"Pocket Dimensional 1000" runs Julien Dorra\'s photographic hunt (<a href="https://github.com/juliendorra/pocket-dimensional-1000">github.com/juliendorra/pocket-dimensional-1000</a>), ported to the camera in Rust: point your computer\'s camera (or a test scene, or a picture) at detail, shoot when a presence is detected, and the receipt prints above the camera. '
        'The camera picture comes from the <a href="https://phasme-chasse-spectrale.juliendorra.chatgpt.site/">Pocket Dimensional 1000</a> mock-up.</p>')
assert '</body>' in s; page.write_text(s.replace('</body>', note + '\n</body>'))
P
touch "$out/.nojekyll"
remote=$(git -C .. remote get-url origin)
git -C "$out" init -q -b gh-pages
git -C "$out" add -A
git -C "$out" -c user.name="$(git config user.name)" -c user.email="$(git config user.email)" commit -q -m "Web emulator, built from $(git -C .. rev-parse --short HEAD)"
git -C "$out" push -q -f "$remote" gh-pages
echo "pushed gh-pages from $out"
