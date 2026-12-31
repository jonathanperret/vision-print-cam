#!/bin/bash
# Runs check suites of our programs in the emulator, by name or all, and says which failed. The whole lot is meant for GitHub
# (.github/workflows/checks.yml). Host only, nothing talks to a camera.
#   tools/checks.sh [--build] [NAME...]      demo devices camera-app camera-live drive windup pagaille kernel pd1000 panorama face-remix cold flashboot flashwrite sdk-examples wasm browser examples
# `sdk-examples`: the library's (rust-sdk/examples). `examples`: the assembler examples of docs/hardware (tools/examples.py); it needs no program of ours built.
# `tests`: those that run on this computer, each crate a suite, `test:FOLDER` (`cargo vpc test`); `builds`: that the programs no suite runs build too. Both only if named.
# With PASSED set (on GitHub) a suite that passed in an earlier run, given exactly the same, is not run again: `same` (tools/passed.py).
# camera-app, camera-live, kernel and flashwrite can be shared between machines: camera-app:2/4 is the second of four shares (tools/share.sh).
# All at once: the emulator waits for nothing, so more suites only take turns at the processor. (Not `browser`, which comes last.)
# --build: builds what these suites run first, the emulator included; each starts as soon as its own programs are there, in the order given. Needs besides: python3 with pillow. Output: checks-out/NAME.txt
cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD OUT=$PWD/checks-out; mkdir -p "$OUT"
# lines that look like failures but are not, or were there before (each explained in the suite named)
EXPECTED='problems: none'
# In the suites that test the library's transfers and the starting of programs (`suite`, below) the caches hold their contents, as on the camera: a program that uses old code or data, or a DMA that misses some, is a failure.
# (Not the stock firmware's own start-up sound, which it does alone too: seen from its routine at 0x02035348, at 02113aa. to 02113c0.)
bad=0
build=; [ "${1:-}" != --build ] || { build=1; shift; }
[ $# -gt 0 ] || set -- demo devices camera-app camera-live drive windup pagaille kernel pd1000 panorama face-remix cold flashboot flashwrite sdk-examples wasm browser examples
programs() {    # SUITE: what it runs
    case ${1%:*} in
        camera-app) echo camera demo hello flashboot ;;
        camera-live) echo camera demo ;;
        flashwrite) echo camera demo flashboot ;;
        cold) echo camera previewr hello ;;
        sdk-examples) echo screen keys sound photo print files webcam webcam-disk faster ;;
        flashboot) echo flashboot demo ;;
        demo|devices|drive|windup|pagaille|pd1000|panorama|face-remix) echo "${1%:*}" ;;
        kernel) echo camera demo hello pd1000 devices doom ;;
        wasm) echo camera demo hello doom ;;
        browser) echo hello pagaille camera drive windup pd1000 ;;
    esac
}
unbuilt() {     # the programs that no suite builds, neither before it (`programs`) nor by itself
    local name others=' media drivers rows installer restorer '
    for name in demo devices camera-app camera-live drive windup pagaille kernel pd1000 panorama face-remix cold flashboot flashwrite sdk-examples wasm browser; do others+="$(programs $name) "; done
    for name in $(sed -n '/^\[\[bin\]\]/,/^name/s/^name *= *"\(.*\)"/\1/p' rust-sdk/*/Cargo.toml); do [[ $others = *" $name "* ]] || echo $name; done
}
built=' '
build() {       # SUITE: what it runs and nothing has built yet. Each program once: a suite may be reading it
    local name wanted=()
    [ $build ] || return 0
    for name in $(programs "$1"); do
        [[ $built != *" $name "* ]] || continue
        built+="$name "
        [ $name = doom ] || wanted+=($name)
    done
    [ ${#wanted[@]} = 0 ] || cargo vpc build "${wanted[@]}" < /dev/null || return 1
    if [[ $(programs "$1") = *doom* ]]; then make -C doom/image < /dev/null || return 1; fi
    [ -z "$emu" ] || { wait $emu && emu=; }
}
emu=
if [ $build ]; then
    python3 re/prepare.py || exit 1
    (cd emu && cargo build --release -p vpcemu) > "$OUT/emu-build.txt" 2>&1 < /dev/null & emu=$!      # meanwhile
fi
known() {       # SUITE: did it pass with exactly what it is given now? $key is the checksum of that, taken once its programs are built and before anything runs
    key=
    [ "${PASSED:-}" ] || return 1
    key=$(python3 tools/passed.py key "$1" $(programs "$1")) || { echo "no checksum for $1: it runs"; key=; return 1; }
    [ -f "$OUT/passed-before/$key" ] || return 1
    cp "$OUT/passed-before/$key" "$OUT/passed/"
    echo "same  $1: passed with the same in run $(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["run"])' "$OUT/passed/$key")"
}
suite() {       # one, and its checksum or nothing; its result is the status
    local asked=$1 name dir run out start status lines
    name=${asked%:*}; [ "$asked" = "$name" ] && export SHARE=1/1 || export SHARE=${asked#*:}
    case $asked in *:*) case $name in camera-app|camera-live|kernel|flashwrite|test) ;; *) echo "$name has no shares"; exit 2 ;; esac ;; esac
    case $name in
        demo) dir=rust-sdk/demo run="./run-emu.sh panic" ;;
        cold) dir=rust-sdk/jt5295 run=./run_cold_checks.sh ;;
        devices|camera-app|drive|windup|pagaille|kernel|pd1000|panorama|face-remix|flashboot|flashwrite) dir=rust-sdk/$name run=./run_emu_checks.sh ;;
        sdk-examples) dir=rust-sdk/examples run=./run_emu_checks.sh ;;
        camera-live) dir=rust-sdk/camera-app run=./run_live_checks.sh ;;
        wasm) dir=emu run="node tools/program-check.mjs" ;;
        test) dir=. run="cargo vpc test ${asked#*:}" ;;
        builds) dir=. run="cargo vpc build $(unbuilt)" ;;       # (none left would be all)
        examples) dir=emu run="python3 ../tools/examples.py" ;;
        browser) dir=emu run="node tools/browser-check.mjs $OUT/browser" ;;
        *) echo "no suite $name"; exit 2 ;;
    esac
    # it costs a quarter more time, and all our programs go through the same library
    case $name in devices|cold|kernel|flashboot) export VPCEMU_CACHE_CONTENTS=1 ;; esac
    out=$dir/emu-out; [ $name != camera-live ] || out=$dir/emu-live; [ $dir != . ] || out=$OUT/${asked//[:\/]/-}
    mkdir -p "$out"; start=$SECONDS
    if [[ $name = wasm || $name = browser ]]; then       # both run emu/web/vpc.wasm
        { emu/build-web.sh && emu/copy-assets.sh; } > "$OUT/$name-build.txt" 2>&1 < /dev/null || { echo "FAIL  $name: emu/build-web.sh, copy-assets.sh"; tail -5 "$OUT/$name-build.txt"; return 1; }
    fi
    [ $dir != . ] || name=${asked//[:\/]/-}
    (cd "$dir" && $run) > "$OUT/$name.txt" 2>&1 < /dev/null; status=$?
    lines=$(grep -E '^PROBLEM|PROBLEMS|problems: *[^ n]|^FAIL|DIFFERENCES|TRACES DIFFER|No such file|Traceback' "$OUT/$name.txt" | grep -vE "$EXPECTED")
    lines+=$(grep -hE 'OLD CODE|OLD DATA|NOT WRITTEN BACK' -r "$OUT/$name.txt" "$out" --include='*.txt' --include='*.log' 2>/dev/null | grep -vE 'sound reads 02113aa|pc=020353[45][0-9a-f]\].* sound reads 02113c0' | sort -u | head -5)
    if [ $status = 0 ] && [ -z "$lines" ]; then echo "ok    $asked ($((SECONDS - start)) s)"
        [ -z "$2" ] || echo "{\"suite\": \"$asked\", \"run\": \"${GITHUB_RUN_ID:-here}\", \"when\": $(date +%s)}" > "$OUT/passed/$2"
        # the card images are most of what a suite leaves, about 1 GB; kept if it failed
        find "$out" -type f \( -name '*.img' -o -name fill.bin \) -delete 2>/dev/null
    else echo "FAIL  $asked: exit $status ($((SECONDS - start)) s)"; echo "$lines" | head -20; tail -5 "$OUT/$name.txt" | cut -c1-300; status=bad; fi
    grep -hE 'unaligned access|unknown instruction' -r "$OUT/$name.txt" "$out" --include='*.txt' --include='*.log' 2>/dev/null | sort | uniq -c | head -10
    [ $status = 0 ]
}
[ -z "${PASSED:-}" ] || { rm -rf "$OUT/passed"; mkdir -p "$OUT/passed"; }
together=() running=() last= all=()
for asked in "$@"; do
    [ "$asked" = tests ] || { all+=("$asked"); continue; }
    folders=$(cargo vpc test --list < /dev/null) && [ -n "$folders" ] || { echo "FAIL  tests: cargo vpc test --list"; exit 1; }
    for folder in $folders; do all+=("test:$folder"); done
done
for asked in "${all[@]}"; do
    [ "$asked" != browser ] || { last=1; continue; }
    build "$asked" > "$OUT/build.txt" 2>&1 || { echo "FAIL  $asked: not built"; tail -40 "$OUT/build.txt" "$OUT/emu-build.txt"; bad=1; continue; }
    ! known "$asked" || continue
    suite "$asked" "$key" > "$OUT/${asked//[:\/]/-}.result" & running+=($!); together+=("$asked")
done
for n in ${running[@]+"${!running[@]}"}; do wait "${running[n]}" || bad=1; cat "$OUT/${together[n]//[:\/]/-}.result"; done
if [ $last ]; then build browser > "$OUT/build.txt" 2>&1 && { known browser || suite browser "$key"; } || { tail -20 "$OUT/build.txt"; bad=1; }; fi
exit $bad
