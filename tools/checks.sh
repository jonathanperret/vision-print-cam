#!/bin/bash
# Runs check suites of our programs in the emulator, by name or all, and says which failed. The whole lot is meant for GitHub
# (.github/workflows/checks.yml). Host only, nothing talks to a camera.
#   tools/checks.sh [NAME...]      demo devices camera-app drive windup pagaille launcher pd1000 cold flashboot flashwrite flashtest wasm browser examples
# `examples`: the assembler examples of docs/hardware (tools/examples.py); it needs no program of ours built.
# Needs: emu built (cargo build --release -p vpcemu), the programs too (cargo vpc build; make -C doom/image), python3 with pillow. Output: checks-out/NAME.txt
cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD OUT=$PWD/checks-out; mkdir -p "$OUT"
# lines that look like failures but are not, or were there before (each explained in the suite named)
EXPECTED='problems: none'
# The caches hold their contents, as on the camera: a program that uses old code or data, or a DMA that misses some, is a failure.
# (Not the stock firmware's own start-up sound, which it does alone too: seen from its routine at 0x02035348, at 02113aa. to 02113c0.)
export VPCEMU_CACHE_CONTENTS=1
bad=0
[ $# -gt 0 ] || set -- demo devices camera-app drive windup pagaille launcher pd1000 cold flashboot flashwrite flashtest wasm browser examples
for name in "$@"; do
    case $name in
        demo) dir=rust-sdk/demo run="./run-emu.sh panic" ;;
        cold) dir=rust-sdk/jt5295 run=./run_cold_checks.sh ;;
        devices|camera-app|drive|windup|pagaille|launcher|pd1000|flashboot|flashwrite|flashtest) dir=rust-sdk/$name run=./run_emu_checks.sh ;;
        wasm) dir=emu run="node tools/program-check.mjs" ;;
        examples) dir=emu run="python3 ../tools/examples.py" ;;
        browser) dir=emu run="node tools/browser-check.mjs $OUT/browser" ;;
        *) echo "no suite $name"; exit 2 ;;
    esac
    mkdir -p "$dir/emu-out"; start=$SECONDS
    if [[ $name = wasm || $name = browser ]]; then       # both run emu/web/vpc.wasm
        emu/build-web.sh > "$OUT/$name-build.txt" 2>&1 < /dev/null || { echo "FAIL  $name: emu/build-web.sh"; tail -5 "$OUT/$name-build.txt"; bad=1; continue; }
    fi
    (cd "$dir" && $run) > "$OUT/$name.txt" 2>&1 < /dev/null; status=$?
    lines=$(grep -E '^PROBLEM|PROBLEMS|problems: *[^ n]|^FAIL|DIFFERENCES|TRACES DIFFER|No such file|Traceback' "$OUT/$name.txt" | grep -vE "$EXPECTED")
    lines+=$(grep -hE 'OLD CODE|OLD DATA|NOT WRITTEN BACK' -r "$OUT/$name.txt" "$dir/emu-out" --include='*.txt' --include='*.log' 2>/dev/null | grep -vE 'sound reads 02113aa|pc=020353[45][0-9a-f]\].* sound reads 02113c0' | sort -u | head -5)
    if [ $status = 0 ] && [ -z "$lines" ]; then echo "ok    $name ($((SECONDS - start)) s)"
        # the card images are most of what a suite leaves, about 1 GB; kept if it failed
        find "$dir/emu-out" -type f \( -name '*.img' -o -name fill.bin \) -delete 2>/dev/null
    else echo "FAIL  $name: exit $status ($((SECONDS - start)) s)"; echo "$lines" | head -20; tail -5 "$OUT/$name.txt" | cut -c1-300; bad=1; fi
    grep -hE 'unaligned access|unknown instruction' -r "$OUT/$name.txt" "$dir/emu-out" --include='*.txt' --include='*.log' 2>/dev/null | sort | uniq -c | head -10
done
exit $bad
