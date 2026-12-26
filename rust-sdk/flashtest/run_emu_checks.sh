#!/bin/bash
# The flash write test in the emulator: a pass, the ways it must stop without writing, faults of the chip, interrupted runs, and that no
# other sector ever changes. Host only: no USB, no camera; the emulator writes a copy of the flash in memory.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=rust-sdk/flashtest/emu-out
DUMP=dumps/stock-flash.bin
EMU=emu/target/release/vpcemu
rm -rf $OUT; mkdir -p $OUT
# Cargo keeps both builds but the program file is made only when it links: touch to link again
(touch rust-sdk/flashtest/src/main.rs && cd rust-sdk/flashtest && cargo build --features refusals) > $OUT/build-refusals.txt 2>&1 || { cat $OUT/build-refusals.txt; exit 1; }
cp rust-sdk/flashtest/build/flashtest.elf $OUT/refusals.elf
(touch rust-sdk/flashtest/src/main.rs && cd rust-sdk/flashtest && cargo build --features wrong-address) > $OUT/build-wrong.txt 2>&1 || { cat $OUT/build-wrong.txt; exit 1; }
cp rust-sdk/flashtest/build/flashtest.elf $OUT/wrong.elf
touch rust-sdk/flashtest/src/main.rs; tools/vpc/target/release/vpc build flashtest > $OUT/build.txt 2>&1 || { cat $OUT/build.txt; exit 1; }
ELF=rust-sdk/flashtest/build/flashtest.elf

# run NAME FLASH SECONDS [options]: log in NAME.log, the flash in NAME.bin (a copy of FLASH if nothing wrote to it)
run() {
    local name=$1 flash=$2 seconds=$3; shift 3
    # the program is the first argument
    $EMU $ELF --sram-noise --allow-flash-writes --flash $flash --flash-out $OUT/$name.bin --seconds $seconds "$@" > $OUT/$name.log 2>&1 || true
    [ -f $OUT/$name.bin ] || cp $flash $OUT/$name.bin
}
says() { grep -aq -- "$2" $OUT/$1.log; }
# what changed from A to B: "nothing", "sector" (only 1ff000..1fffff), or "ELSEWHERE"
changed() {
    python3 -I -c '
import sys
a, b = (open(p, "rb").read() for p in sys.argv[1:])
print("nothing" if a == b else "sector" if a[:0x1ff000] == b[:0x1ff000] and len(b) == 0x200000 else "ELSEWHERE")' "$1" "$2"
}
# check NAME FLASH-BEFORE CHANGED TEXT...
check() {
    local name=$1 before=$2 want=$3; shift 3
    local got; got=$(changed $before $OUT/$name.bin)
    local text missing=
    for text in "$@"; do says $name "$text" || missing="$missing '$text'"; done
    if [ "$got" = "$want" ] && [ -z "$missing" ]; then echo "ok $name"; else echo "PROBLEM: $name: changed $got (wanted $want)$missing"; fi
}
with() {        # FILE ADDRESS HEXBYTES: the dump with these bytes
    python3 -I -c '
import sys
d = bytearray(open(sys.argv[1], "rb").read())
at, data = int(sys.argv[3], 16), bytes.fromhex(sys.argv[4])
d[at:at + len(data)] = data
open(sys.argv[2], "wb").write(d)' $DUMP "$@"
}
# the flash has been summed by then: a block read takes its time in the emulator
S=8:SHUTTER:0.2

# All the runs first, those that need nothing of another side by side; the verdicts are below.
with $OUT/foreign.in 1ff100 123456789abcdef0123456789abcdef0
with $OUT/not-stock.in 2600 00000000
run no-key $DUMP 7 &
run pass $DUMP 18 --key $S &
run other-chip $DUMP 18 --key $S --flash-id 856015 &
run unknown-chip $DUMP 11 --key $S --flash-id 1f4015 &
run protected $DUMP 11 --key $S --flash-status 1c00 &
run foreign $OUT/foreign.in 11 --key $S &
run not-stock $OUT/not-stock.in 11 --key $S &
ELF=$OUT/wrong.elf run wrong-address $DUMP 11 --key $S &
run locked $DUMP 18 --key $S --flash-locked &
run wont-clear $DUMP 18 --key $S --flash-fault 1ff318:7:wont-clear &
run wont-set $DUMP 18 --key $S --flash-fault 1ff318:7:wont-set &
run weak $DUMP 18 --key $S --flash-fault 1ff318:7:weak &
run leave $DUMP 18 --key 8:M:0.2 &
run stopped $DUMP 8.15 --key $S &
ELF=$OUT/refusals.elf run refusals $DUMP 11 &
wait
# from the flash that `leave` or `stopped` left; and states that a write or an erase cut short can leave
python3 -I - $OUT <<'END'
import random, sys
full = open(sys.argv[1] + '/leave.bin', 'rb').read()
dump = open('dumps/stock-flash.bin', 'rb').read()
random.seed(1)
def state(name, sector):
    open(f'{sys.argv[1]}/{name}.in', 'wb').write(dump[:0x1ff000] + sector)
s = full[0x1ff000:]
state('half-page', s[:0x380] + b'\xff' * (0x1000 - 0x380))
state('half-erased', b'\xff' * 0x800 + s[0x800:])
state('weakly-erased', bytes(b | random.getrandbits(8) for b in s))
state('half-bits', bytes(b | random.getrandbits(8) for b in s[:256]) + b'\xff' * 0xf00)
END
run again $OUT/leave.bin 11 &
run erase-later $OUT/leave.bin 18 --key $S &
run stopped-next $OUT/stopped.bin 18 --key $S &
for name in half-page half-erased weakly-erased half-bits; do
    run $name $OUT/$name.in 18 --key $S &
done
wait
# the keys pressed over USB, as for a run with nobody at the camera: the same scripts as there, with the emulator
for script in write leave; do
    python3 tools/camtest.py --emulator $OUT/refusals.elf --emu "--allow-flash-writes --flash-out $OUT/usb-$script.bin" --out $OUT/usb-$script rust-sdk/flashtest/$script.cam > $OUT/usb-$script.log 2>&1 || true &
done
wait

check no-key $DUMP nothing 'own reads agree: 002600, 1f8000, 1ff000' 'SHUTTER: write, check, erase' 'rest 000000-1fefff: CRC 36687bed' '000000-1f7fff as the dump: yes'
check pass $DUMP nothing 'PASS: sector blank again, rest unchanged' '16 pages written: wrong bits 0, unstable 0' 'rest CRC after: 36687bed'
# nothing differs at the end: that it did write is seen in the log
says pass 'SPI flash sector 1ff000 erased' && echo "ok pass-wrote" || echo "PROBLEM: pass wrote nothing"
check other-chip $DUMP nothing 'chip 856015' 'PASS: sector blank again, rest unchanged'

# nothing is written
check unknown-chip $DUMP nothing 'FAIL: unknown chip 1f4015, nothing written'
check protected $DUMP nothing 'chip 5e4015, status 1c 00' 'FAIL: status registers not as expected'
# data that is not ours: (a few zero bytes where our pages hold zeros could not be told apart)
check foreign $OUT/foreign.in nothing 'FAIL: sector 1ff000 holds something else, nothing written'
check not-stock $OUT/not-stock.in nothing 'FAIL: the page at 2600 is not the stock one'

check wrong-address $DUMP nothing 'FAIL: own read differs at 002600, nothing written'
! says wrong-address 'SPI flash sector' || echo "PROBLEM: wrong-address wrote"

# a chip that does not do what it is told
check locked $DUMP nothing 'page  0: ffffffff wrong' 'FAIL: wrong bits'
check wont-clear $DUMP nothing 'page  3: 80400100 wrong 0/1 unstable 0/0' 'FAIL: wrong bits 1, unstable 0 (sector erased)'
check wont-set $DUMP sector 'not blank 1 bits' 'FAIL: not blank after the erase'
check weak $DUMP nothing 'page  3:' 'FAIL: wrong bits'

# left written, read again after a power cut, then erased
check leave $DUMP sector 'PASS so far, pages LEFT written' 'rest CRC after: 36687bed'
check again $OUT/leave.bin nothing 'sector 1ff000: ours from before, 16/16 pages whole' 'against all 16: 0 bits differ, 0 unstable'
check erase-later $OUT/leave.bin sector 'ours from before' 'PASS: sector blank again'
[ "$(changed $DUMP $OUT/erase-later.bin)" = nothing ] && echo "ok erase-later-is-the-dump" || echo "PROBLEM: erase-later does not give the dump back"

# interrupted: a run stopped while it writes, and states that a write or an erase cut short can leave; the next start only erases
check stopped $DUMP sector 'SHUTTER: write, check, erase'
check stopped-next $OUT/stopped.bin sector 'ours from before' 'PASS: sector blank again'
for name in half-page half-erased weakly-erased half-bits; do
    check $name $OUT/$name.in sector 'ours from before' 'PASS: sector blank again'
done

# the writing routine refuses every place outside its 4 KB
refused=$(grep -ac 'FT refusal: .*: Err(Place)' $OUT/refusals.log || true)
asked=$(grep -ac 'FT refusal:' $OUT/refusals.log || true)
if [ "$refused" = 14 ] && [ "$asked" = 14 ] && [ "$(changed $DUMP $OUT/refusals.bin)" = nothing ] && ! says refusals 'SPI flash sector'; then
    echo "ok refusals"
else
    echo "PROBLEM: refusals: $refused of $asked"
fi
for script in write leave; do
    grep -q '^PASS' $OUT/usb-$script.log && echo "ok usb-$script" || { echo "PROBLEM: usb-$script"; tail -3 $OUT/usb-$script.log; }
done
rm -f $OUT/*.bin $OUT/*.in
