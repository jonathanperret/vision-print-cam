#!/bin/bash
# Assemble the files of the published page into the folder OUT (used by .github/workflows/pages.yml).
# Needs web/vpc.wasm (build-web.sh) and the files in web/assets (copy-assets.sh) already made. A missing file stops it.
#   assemble-site.sh OUT
set -eu
cd "$(dirname "$0")"
out=$1
cp web/index.html web/style.css web/app.js web/vpc.js web/audio-worklet.js web/vpc.wasm "$out/"
# the camera picture (from the Pocket Dimensional 1000 mock-up, published on the owner's say)
cp web/camera.png "$out/"
# the programs, and the flash dump of the stock firmware
cp -R web/assets "$out/"
# the hardware reference, from docs/hardware (PYTHON: one that has docs/web/requirements.txt)
"${PYTHON:-python3}" ../docs/web/build.py "$out/hardware"
python3 - "$out" <<'P'
import sys, pathlib
out = pathlib.Path(sys.argv[1])
page = out / 'index.html'; s = page.read_text()
note = ('<p class="about" style="max-width:60em;margin:1.5em auto;font-size:.85em;opacity:.8;line-height:1.5">'
        'An emulator of the Vision print camera 211646 (a kids\' camera with a thermal printer) running, unmodified, the same programs '
        'we load into the real camera\'s RAM. Source, notes and the real thing: '
        '<a href="https://github.com/jonathanperret/vision-print-cam">github.com/jonathanperret/vision-print-cam</a>. '
        'DOOM\'s engine is GBADoom by doomhack, ported to this camera family by matu6968 (GPL v2). '
        'DOOM and its shareware data are &copy; id Software. '
        'The menu also runs two no_std Rust programs (rust-sdk/ in the same repository): a small example, and a demo with a fire effect, 3D shapes, a little game with sound and a key tester. "Camera" is the application we put in the camera in place of its own firmware: photos, films, printing, and a card with games. "Sunday Drive" is a quiet driving game in Rust. "Windup Post", also in Rust, sends a clockwork postman through a toy town with parcels to deliver. "La Grande Pagaille", in French, races bathtubs, dumpers and helicopters from Normandy to Mars. In the programs that print, the paper comes out above the camera (the paper and print head are emulator models). '
        '"Pocket Dimensional 1000" runs Julien Dorra\'s photographic hunt (<a href="https://github.com/juliendorra/pocket-dimensional-1000">github.com/juliendorra/pocket-dimensional-1000</a>), ported to the camera in Rust: point your computer\'s camera (or a test scene, or a picture) at detail, shoot when a presence is detected, and the receipt prints above the camera. '
        'Two more programs of theirs are ported too: "Panorama" (<a href="https://github.com/juliendorra/printer-cam-panorama">github.com/juliendorra/printer-cam-panorama</a>), which joins shots into one long print, and "Face Remix" (<a href="https://github.com/juliendorra/printer-cam-face-remix">github.com/juliendorra/printer-cam-face-remix</a>), which mixes two portraits; its test portraits are public-domain pictures of the US Navy and NASA. '
        '"Stock firmware" boots the camera\'s own firmware from the dump of its flash (&copy; its makers) and its chip\'s BootROM. '
        'The camera picture comes from the <a href="https://phasme-chasse-spectrale.juliendorra.chatgpt.site/">Pocket Dimensional 1000</a> mock-up.</p>')
# over plain http browsers refuse the computer's camera and the sound (AudioWorklet): go to https, same address
redirect = '<script>if (location.protocol === "http:") location.replace("https:" + location.href.slice(5));</script>'
assert '</body>' in s and s.count('<head>\n') == 1
page.write_text(s.replace('</body>', note + '\n</body>').replace('<head>\n', '<head>\n' + redirect + '\n'))
P
