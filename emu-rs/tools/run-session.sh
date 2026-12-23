#!/bin/bash
# Run the scripted session of tools/session.sh in one emulator.
#   tools/run-session.sh OUTDIR PROGRAM [extra options]
# PROGRAM is vpcemu-rs or a C vpcemu; screenshots, doom.wav and stderr.txt go to OUTDIR.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/session.sh"
out="$1"; program="$2"; shift 2
mkdir -p "$out"
args=(doom --ladder last --headless --seconds "$SESSION_SECONDS" --wav "$out/doom.wav")
for k in $SESSION_KEYS; do args+=(--key "$k"); done
for t in $SESSION_SHOTS; do args+=(--shot "$t:$out/shot-$t.png"); done
"$program" "${args[@]}" "$@" 2> "$out/stderr.txt"
tail -n 3 "$out/stderr.txt"
