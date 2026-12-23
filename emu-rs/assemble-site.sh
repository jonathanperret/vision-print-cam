#!/bin/bash
# Assemble the files of the published page into the folder OUT (shared by publish-pages.sh and the workflow
# .github/workflows/pages.yml). Needs web/vpc.wasm (build-web.sh) and the Rust images in web/assets (copy-assets.sh) already made.
#   assemble-site.sh OUT [BASE]
# BASE is where the files that cannot be built from the repository come from: assets/doom.* (the DOOM image, built with the camera's
# cross-compiler), assets/printer4/ and camera.png (a third-party mock-up, not in Git). Default: web/ (a local build, as publish-pages.sh
# does). The workflow passes a checkout of the current gh-pages branch, so they are carried over unchanged.
# The injected text is in this one place, so both ways give the same page.
set -eu
cd "$(dirname "$0")"
out=$1
base=${2:-web}
WAD_URL="https://raw.githubusercontent.com/matu6968/Action_Digital_Kids_Camera_DOOM/c3c8668/wad/doom1_e1m1.wad"
cp web/index.html web/style.css web/app.js web/vpc.js web/audio-worklet.js web/vpc.wasm "$out/"
# the camera picture (from the Pocket Dimensional 1000 mock-up, published on the owner's say); without it the page draws its own frame
[ -f "$base/camera.png" ] && cp "$base/camera.png" "$out/"
mkdir "$out/assets"
cp "$base"/assets/doom.manifest.json "$base"/assets/doom.segment*.bin "$out/assets/"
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
if [ -f "$base/assets/printer4/printer4.manifest.json" ]; then
    mkdir "$out/assets/printer4"
    cp "$base"/assets/printer4/printer4.manifest.json "$base"/assets/printer4/printer4.segment*.bin "$out/assets/printer4/"
fi
# Pocket Dimensional 1000 (rust-sdk/pd1000, ?prog=pd1000), when copy-assets.sh found it
if [ -f web/assets/pd1000/pd1000.manifest.json ]; then
    mkdir "$out/assets/pd1000"
    cp web/assets/pd1000/pd1000.manifest.json web/assets/pd1000/pd1000.segment*.bin "$out/assets/pd1000/"
fi
# Sunday Drive (rust-sdk/drive, ?prog=drive), when copy-assets.sh found it
if [ -f web/assets/drive/drive.manifest.json ]; then
    mkdir "$out/assets/drive"
    cp web/assets/drive/drive.manifest.json web/assets/drive/drive.segment*.bin "$out/assets/drive/"
fi
# the stock firmware (?prog=stock): the flash dump and the BootROM, both in this repository
mkdir "$out/assets/stock"
cp web/assets/stock/bootrom.bin web/assets/stock/stock-flash.bin "$out/assets/stock/"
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
        '"Stock firmware" boots the camera\'s own firmware from the dump of its flash (&copy; its makers) and its chip\'s BootROM. '
        'The camera picture comes from the <a href="https://phasme-chasse-spectrale.juliendorra.chatgpt.site/">Pocket Dimensional 1000</a> mock-up.</p>')
assert '</body>' in s; page.write_text(s.replace('</body>', note + '\n</body>'))
P
touch "$out/.nojekyll"
