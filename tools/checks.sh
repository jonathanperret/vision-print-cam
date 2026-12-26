#!/bin/bash
# Runs check suites of our programs in the emulator, by name or all, and says which failed. The whole lot is meant for GitHub
# (.github/workflows/checks.yml). Host only, nothing talks to a camera.
#   tools/checks.sh [--build] [NAME...]      demo devices camera-app camera-live drive windup pagaille launcher pd1000 cold flashboot flashwrite flashtest wasm browser examples
# `examples`: the assembler examples of docs/hardware (tools/examples.py); it needs no program of ours built.
# camera-app, camera-live, launcher and flashwrite can be shared between machines: camera-app:2/4 is the second of four shares (tools/share.sh).
# All at once: the emulator waits for nothing, so more suites only take turns at the processor. (Not `wasm` and `browser`: they come last, on the same page.)
# --build: only builds what these suites run, the emulator included. Needs besides: python3 with pillow. Output: checks-out/NAME.txt
cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD OUT=$PWD/checks-out; mkdir -p "$OUT"
# lines that look like failures but are not, or were there before (each explained in the suite named)
EXPECTED='problems: none'
# The caches hold their contents, as on the camera: a program that uses old code or data, or a DMA that misses some, is a failure.
# (Not the stock firmware's own start-up sound, which it does alone too: seen from its routine at 0x02035348, at 02113aa. to 02113c0.)
export VPCEMU_CACHE_CONTENTS=1
bad=0
build=; [ "${1:-}" != --build ] || { build=1; shift; }
[ $# -gt 0 ] || set -- demo devices camera-app camera-live drive windup pagaille launcher pd1000 cold flashboot flashwrite flashtest wasm browser examples
if [ $build ]; then
    programs=() doom=
    for name in "$@"; do
        case ${name%:*} in
            camera-app) programs+=(camera demo launcher keys flashboot) ;;
            camera-live) programs+=(camera demo) ;;
            flashwrite) programs+=(camera demo flashboot) ;;
            cold) programs+=(camera previewr hello) ;;
            flashboot) programs+=(flashboot demo) ;;
            demo|devices|drive|windup|pagaille|pd1000|flashtest) programs+=("$name") ;;
            examples) ;;
            launcher) programs+=(launcher demo hello drive keys pd1000 windup devices); doom=1 ;;
            wasm|browser) programs+=(launcher demo hello camera drive windup keys); doom=1 ;;
            *) echo "no suite $name"; exit 2 ;;
        esac
    done
    python3 re/prepare.py || exit 1
    (cd emu && cargo build --release -p vpcemu) > "$OUT/emu-build.txt" 2>&1 < /dev/null & emu=$!      # meanwhile
    if [ ${#programs[@]} -gt 0 ]; then cargo vpc build $(printf '%s\n' "${programs[@]}" | sort -u) || bad=1; fi
    [ -z "$doom" ] || make -C doom/image || bad=1
    wait $emu || { tail -40 "$OUT/emu-build.txt"; bad=1; }
    exit $bad
fi
suite() {       # one; its result is the status
    local asked=$1 name dir run out start status lines
    name=${asked%:*}; [ "$asked" = "$name" ] && export SHARE=1/1 || export SHARE=${asked#*:}
    case $asked in *:*) case $name in camera-app|camera-live|launcher|flashwrite) ;; *) echo "$name has no shares"; exit 2 ;; esac ;; esac
    case $name in
        demo) dir=rust-sdk/demo run="./run-emu.sh panic" ;;
        cold) dir=rust-sdk/jt5295 run=./run_cold_checks.sh ;;
        devices|camera-app|drive|windup|pagaille|launcher|pd1000|flashboot|flashwrite|flashtest) dir=rust-sdk/$name run=./run_emu_checks.sh ;;
        camera-live) dir=rust-sdk/camera-app run=./run_live_checks.sh ;;
        wasm) dir=emu run="node tools/program-check.mjs" ;;
        examples) dir=emu run="python3 ../tools/examples.py" ;;
        browser) dir=emu run="node tools/browser-check.mjs $OUT/browser" ;;
        *) echo "no suite $name"; exit 2 ;;
    esac
    out=$dir/emu-out; [ $name != camera-live ] || out=$dir/emu-live
    mkdir -p "$out"; start=$SECONDS
    if [[ $name = wasm || $name = browser ]]; then       # both run emu/web/vpc.wasm
        { emu/build-web.sh && emu/copy-assets.sh; } > "$OUT/$name-build.txt" 2>&1 < /dev/null || { echo "FAIL  $name: emu/build-web.sh, copy-assets.sh"; tail -5 "$OUT/$name-build.txt"; return 1; }
    fi
    (cd "$dir" && $run) > "$OUT/$name.txt" 2>&1 < /dev/null; status=$?
    lines=$(grep -E '^PROBLEM|PROBLEMS|problems: *[^ n]|^FAIL|DIFFERENCES|TRACES DIFFER|No such file|Traceback' "$OUT/$name.txt" | grep -vE "$EXPECTED")
    lines+=$(grep -hE 'OLD CODE|OLD DATA|NOT WRITTEN BACK' -r "$OUT/$name.txt" "$out" --include='*.txt' --include='*.log' 2>/dev/null | grep -vE 'sound reads 02113aa|pc=020353[45][0-9a-f]\].* sound reads 02113c0' | sort -u | head -5)
    if [ $status = 0 ] && [ -z "$lines" ]; then echo "ok    $asked ($((SECONDS - start)) s)"
        # the card images are most of what a suite leaves, about 1 GB; kept if it failed
        find "$out" -type f \( -name '*.img' -o -name fill.bin \) -delete 2>/dev/null
    else echo "FAIL  $asked: exit $status ($((SECONDS - start)) s)"; echo "$lines" | head -20; tail -5 "$OUT/$name.txt" | cut -c1-300; status=bad; fi
    grep -hE 'unaligned access|unknown instruction' -r "$OUT/$name.txt" "$out" --include='*.txt' --include='*.log' 2>/dev/null | sort | uniq -c | head -10
    [ $status = 0 ]
}
together=() last=()
for asked in "$@"; do
    case $asked in wasm|browser) last+=("$asked") ;; *) together+=("$asked") ;; esac
done
running=()
for asked in ${together[@]+"${together[@]}"}; do suite "$asked" > "$OUT/${asked//[:\/]/-}.result" & running+=($!); done
for n in ${running[@]+"${!running[@]}"}; do wait "${running[n]}" || bad=1; cat "$OUT/${together[n]//[:\/]/-}.result"; done
for asked in ${last[@]+"${last[@]}"}; do suite "$asked" || bad=1; done
exit $bad
