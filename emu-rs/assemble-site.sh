#!/bin/bash
# Assemble the files of the published page into the folder OUT (used by .github/workflows/pages.yml).
# Needs web/vpc.wasm (build-web.sh) and the images in web/assets (copy-assets.sh) already made. A missing file stops it.
#   assemble-site.sh OUT
set -eu
cd "$(dirname "$0")"
out=$1
WAD_URL="https://raw.githubusercontent.com/matu6968/Action_Digital_Kids_Camera_DOOM/c3c8668/wad/doom1_e1m1.wad"
cp web/index.html web/style.css web/app.js web/vpc.js web/audio-worklet.js web/vpc.wasm "$out/"
# the camera picture (from the Pocket Dimensional 1000 mock-up, published on the owner's say)
cp web/camera.png "$out/"
mkdir "$out/assets"
# the DOOM image published is always the committed one, not a local build that copy-assets.sh may have put in web/assets
cp ../doom/image/doom.manifest.json ../doom/image/doom.segment*.bin "$out/assets/"
# the Rust programs: example, demo, Pocket Dimensional 1000, Sunday Drive
for image in rust/hello-rust rust-demo/vpc-demo pd1000/pd1000 drive/drive; do
    mkdir "$out/assets/${image%/*}"
    cp web/assets/$image.manifest.json web/assets/$image.segment*.bin "$out/assets/${image%/*}/"
done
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
        'The menu also runs two no_std Rust programs (rust-sdk/ in the same repository) linked with the camera\'s C SDK: a small example, and a demo with a fire effect, 3D shapes, a little game with sound and a key tester. "Sunday Drive" is a quiet driving game in Rust. In the programs that print, the paper comes out above the camera (the paper and print head are emulator models). '
        '"Pocket Dimensional 1000" runs Julien Dorra\'s photographic hunt (<a href="https://github.com/juliendorra/pocket-dimensional-1000">github.com/juliendorra/pocket-dimensional-1000</a>), ported to the camera in Rust: point your computer\'s camera (or a test scene, or a picture) at detail, shoot when a presence is detected, and the receipt prints above the camera. '
        '"Stock firmware" boots the camera\'s own firmware from the dump of its flash (&copy; its makers) and its chip\'s BootROM. '
        'The camera picture comes from the <a href="https://phasme-chasse-spectrale.juliendorra.chatgpt.site/">Pocket Dimensional 1000</a> mock-up.</p>')
# over plain http browsers refuse the computer's camera and the sound (AudioWorklet): go to https, same address
redirect = '<script>if (location.protocol === "http:") location.replace("https:" + location.href.slice(5));</script>'
assert '</body>' in s and s.count('<head>\n') == 1
page.write_text(s.replace('</body>', note + '\n</body>').replace('<head>\n', '<head>\n' + redirect + '\n'))
P
