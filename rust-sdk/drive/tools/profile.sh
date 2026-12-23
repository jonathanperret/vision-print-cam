#!/bin/bash
# Where the time goes: samples the emulator's program counter over a scripted drive.   tools/profile.sh [SECONDS]
cd "$(dirname "$0")/.."
VPC_PROFILE_OUT=emu-out/pc.txt ../../emu-rs/target/release/vpcemu-rs run build/drive.manifest.json --profile --seconds "${1:-30}" --key 3:DOWN:0.15 --key 4:SHUTTER:0.15 --key 5:UP:0.15 --key 6:SHUTTER:0.15 --key 7:DOWN:0.2 --key 8:DOWN:0.2 > /dev/null 2>&1
../../appotech-sdk/toolchain/install/bin/or1k-appotech-elf-nm -C -n build/drive.elf | grep -i " t " > emu-out/syms.txt
python3 - <<'P'
import bisect, collections
s = [(int(l.split()[0], 16), ' '.join(l.split()[2:])) for l in open('emu-out/syms.txt')]
a = [x[0] for x in s]; c = collections.Counter(); n = 0
for l in open('emu-out/pc.txt'):
    p, k = l.split()[:2]; k = int(k); n += k
    c[s[max(0, bisect.bisect_right(a, int(p, 16)) - 1)][1]] += k
for f, k in c.most_common(16): print(f'{k * 100 / n:5.1f} %  {f[:110]}')
P
