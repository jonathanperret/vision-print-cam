#!/bin/bash
# Run irqtests in the emulator with several invented CPU behaviours (../../emu-rs/core/src/irq.rs) and check that it reports each for what it
# is, and that it writes nothing it should not. Host only.   make && (cd ../../emu-rs && cargo build --release -p vpcemu-rs) && ./run_emu_checks.sh
set -u
cd "$(dirname "$0")"; mkdir -p emu-out
EMU=../../emu-rs/target/release/vpcemu-rs
STOCKLIKE="8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc,838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001"
run() {   # name, seconds, VPCEMU_IRQ, extra emulator options...
    local name=$1 seconds=$2 irq=$3; shift 3
    VPCEMU_IRQ=$irq VPCEMU_WTRACE=/dev/stdout $EMU doom --manifest build/irqtests.manifest.json --no-wad --headless --seconds "$seconds" --scale 2 \
        --shot "$(python3 -c "print($seconds - 0.2)")":emu-out/"$name".png -v "$@" 2> emu-out/"$name".log | python3 check.py aggregate emu-out/"$name".json
}
run plain 13 on --spr "$STOCKLIKE" &
run nobank 13 nobank,otherset --spr "$STOCKLIKE,4804=00000080" &
run noflags 13 noflags &
run nopreempt 13 nopreempt --spr "18=00000004" &
run never 13 never &
wait
run risky 22 on --spr "$STOCKLIKE" --key 12:SHUTTER:0.3 --key 21:M:0.3 &
run stall 16 on,stall:11 --key 12:SHUTTER:0.3 &
run skip 22 on,stall:11 --key 12:DOWN:0.3 --key 13:SHUTTER:0.3 &
run poweroff 18 on --key 12:POWER:4.5 --shot 14.5:emu-out/poweroff-2s5.png --shot 15.5:emu-out/poweroff-3s5.png &
run pb6high 5 on --spr "$STOCKLIKE,8004=00000062" &
wait
python3 check.py check
