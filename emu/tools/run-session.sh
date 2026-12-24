#!/bin/bash
# Run the scripted session of tools/session.sh in one emulator.
#   tools/run-session.sh OUTDIR PROGRAM [extra options]
# PROGRAM is a vpcemu; screenshots, sound.wav and stderr.txt go to OUTDIR.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/session.sh"
out="$1"; program="$2"; shift 2
mkdir -p "$out"
python3 "$here/mkfat32.py" "$out/card.img" "${SESSION_CARD%%=*}=$here/../../${SESSION_CARD#*=}" > /dev/null
args=("$here/../../$SESSION_PROGRAM" --sd "$out/card.img" --ladder last --seconds "$SESSION_SECONDS" --wav "$out/sound.wav")
for k in $SESSION_KEYS; do args+=(--key "$k"); done
for t in $SESSION_SHOTS; do args+=(--shot "$t:$out/shot-$t.png"); done
"$program" "${args[@]}" "$@" 2> "$out/stderr.txt"
tail -n 3 "$out/stderr.txt"
