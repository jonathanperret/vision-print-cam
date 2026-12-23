#!/bin/bash
# run_emu_checks.sh OUTDIR   plays the test videos of mkavi.py with the stock firmware in emu-rs (Play Back page, SHUTTER to
# play) and checks what ../video-parser.md says. Needs Pillow and emu-rs/target/release/vpcemu-rs (or B=path). Under a minute.
OUT=${1:?usage: run_emu_checks.sh OUTDIR}
mkdir -p "$OUT" && OUT=$(cd "$OUT" && pwd) || exit 1
cd "$(dirname "$0")/../.." || exit 1
B=${B:-emu-rs/target/release/vpcemu-rs}
[ -x "$B" ] || { echo "no $B: cargo build --release in emu-rs"; exit 1; }
python3 re/video/mkavi.py "$OUT" > /dev/null || exit 1
one() {  # NAME SECONDS: 02063a34 = file read (r4 buffer, r5 length), 02044700 = the header parser has returned
  python3 emu-rs/tools/mkfat32.py "$OUT/$1.img" VIDEO/MOV00001.AVI="$OUT/$1.avi" > /dev/null
  # head: after a crash the trace repeats for ever
  timeout 100 "$B" stock --root . --seconds "$2" --sd "$OUT/$1.img" --key 2.6:DOWN:0.4 --key 3.8:DOWN:0.4 \
    --key 5.6:SHUTTER:0.4 --key 7.5:SHUTTER:0.4 --pc-trace 2063a34,2044700 \
    --dump 2082d70:2:"$OUT/$1.vars" --dump 2109600:800:"$OUT/$1.jpegbuf" 2>&1 | head -c 2000000 > "$OUT/$1.log"
}
for n in ok odmlok frame audio; do one $n 8.4 & done
for n in neg frame0 stack odml sos dht; do one $n 6.6 & done
wait
fail=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; fail=1; fi; }
log() { grep -qE "$2" "$OUT/$1.log"; }
max() { grep ' 02063a34 ' "$OUT/$1.log" | sed 's/.* r5=\([0-9a-f]*\).*/\1/' | sort | tail -1; }
vars() { od -An -tx1 "$OUT/$1.vars" | tr -d ' \n'; }
for n in ok odmlok; do
  check "$n: the parser returns, no read over 32 KiB" 'log '$n' " 02044700 " && [[ "$(max '$n')" < 00008001 ]]'
done
check "neg: the parser is still running 0.9 s later" '! log neg " 02044700 " && log neg "emulated seconds"'
check "frame: 0x120a1a bytes into a 0x80000 buffer" '[ "$(max frame)" = 00120a1a ]'
check "frame0: the same before playing" '[ "$(max frame0)" = 0012093a ]'
check "stack: the stack pointer becomes 41414141" 'log stack "EXCEPTION.*r1=41414141"'
check "audio: 0x20008 bytes into a 0x2000 buffer" '[ "$(max audio)" = 00020008 ]'
check "odml: 0x20110 bytes into a 0x8000 buffer" '[ "$(max odml)" = 00020110 ]'
check "sos: 1, 1 written at 02082d70 (0, 0 in ok)" '[ "$(vars sos)" = 0101 ] && [ "$(vars ok)" = 0000 ]'
check "dht: filler after the last table (offset 796)" '[ "$(tail -c +797 "$OUT/dht.jpegbuf" | head -c 228 | tr -d A | wc -c)" = 0 ]'
exit $fail
