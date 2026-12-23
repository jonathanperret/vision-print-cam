#!/bin/bash
# Runs check suites of our programs in the emulator, by name, and says which failed. The whole lot is meant for GitHub
# (.github/workflows/checks.yml): it keeps every core busy for minutes. Host only, nothing talks to a camera.
#   tools/checks.sh NAME...      preview photo irq cpu keys demo devices drive pd1000 session wasm browser
#                                print-short: photo-print's zero and paperout runs only, for a change of the emulator
# Which of them a change needs: tools/choose_suites.py.
# Needs: emu built (cargo build --release -p vpcemu), the C programs built, python3 with pyelftools and pillow; preview then photo before
# devices, drive and pd1000 (they compare with write lists those two make; photo alone makes preview's DOOM lists itself). Output: checks-out/NAME.txt
cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD OUT=$PWD/checks-out; mkdir -p "$OUT"
# lines that look like failures but are not, or were there before (each explained in the suite named)
EXPECTED='problems: none|HEAD CHECK PROBLEMS: emu-out/pd1000-stocklike.head.txt'
bad=0
for name in "$@"; do
    case $name in
        preview|photo) dir=c-programs/${name/photo/photo-print} run=./run_emu_checks.sh ;;
        print-short) dir=c-programs/photo-print run="./run_emu_checks.sh zero paperout" ;;
        irq) dir=c-programs/irqtests run=./run_emu_checks.sh ;;
        cpu) dir=c-programs/cputests run="python3 check_writes.py" ;;
        keys) dir=rust-sdk/keymeasure run=./run_emu_checks.sh ;;
        demo) dir=rust-sdk/demo run=./run-emu.sh ;;
        devices|drive|pd1000) dir=rust-sdk/$name run=./run_emu_checks.sh ;;
        session) dir=emu run="tools/check-equivalence.sh $OUT/session" ;;
        wasm) dir=emu run="node tools/program-check.mjs" ;;
        browser) dir=emu run="node tools/browser-check.mjs $OUT/browser" ;;
        *) echo "no suite $name"; exit 2 ;;
    esac
    mkdir -p "$dir/emu-out"; start=$SECONDS
    if [[ $name = photo || $name = print-short ]] && ! ls c-programs/preview/emu-out/doom-*.json > /dev/null 2>&1; then
        (cd c-programs/preview && DOOM_ONLY=1 ./run_emu_checks.sh) > "$OUT/$name-doom-lists.txt" 2>&1 < /dev/null || { echo "FAIL  $name: preview's DOOM lists"; bad=1; }
    fi
    if [[ $name = wasm || $name = browser ]]; then       # both run emu/web/vpc.wasm
        emu/build-web.sh > "$OUT/$name-build.txt" 2>&1 < /dev/null || { echo "FAIL  $name: emu/build-web.sh"; tail -5 "$OUT/$name-build.txt"; bad=1; continue; }
    fi
    (cd "$dir" && $run) > "$OUT/$name.txt" 2>&1 < /dev/null; status=$?
    lines=$(grep -E '^PROBLEM|PROBLEMS|problems: *[^ n]|^FAIL|DIFFERENCES|TRACES DIFFER|No such file|Traceback' "$OUT/$name.txt" | grep -vE "$EXPECTED")
    if [ $status = 0 ] && [ -z "$lines" ]; then echo "ok    $name ($((SECONDS - start)) s)"
    else echo "FAIL  $name: exit $status ($((SECONDS - start)) s)"; echo "$lines" | head -20; tail -5 "$OUT/$name.txt" | cut -c1-300; bad=1; fi
    grep -hE 'unaligned access|unknown instruction' -r "$OUT/$name.txt" "$dir/emu-out" --include='*.txt' --include='*.log' 2>/dev/null | sort | uniq -c | head -10
done
exit $bad
