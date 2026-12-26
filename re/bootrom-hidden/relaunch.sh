#!/bin/bash
# waits for the camera's own application, then starts APPS/00probe.elf from its list
M=${VPC_MAIN:-$(cd "$(dirname "$0")/../.." && pwd)}
python3 $M/tools/camqueue/camqueue.py take "vision-print-caméra" "ROM probe: starting it again" >/dev/null || { echo "another session has the camera"; exit 1; }
O=${TMPDIR:-/tmp}/romprobe-relaunch; mkdir -p $O
for i in $(seq 40); do
  P=$(ioreg -p IOUSB -l -w0 | grep '"idProduct"' | grep -o '1308[01]' | head -1)
  [ "$P" = 13080 ] && break
  sleep 1
done
[ "$P" = 13080 ] || { echo "no camera application (product $P)"; exit 1; }
# a fresh start of the application, so that its menu is on Photo
$M/.venv/bin/python $M/tools/apxd.py reboot >/dev/null 2>&1
for i in $(seq 20); do ioreg -p IOUSB -l -w0 | grep -q '"idProduct" = 13080' || break; sleep 0.5; done
for i in $(seq 40); do ioreg -p IOUSB -l -w0 | grep -q '"idProduct" = 13080' && break; sleep 1; done
sleep 7
D=$(diskutil list external physical | grep -o '^/dev/disk[0-9]*' | tail -1); [ -n "$D" ] && diskutil unmountDisk $D >/dev/null
$M/.venv/bin/python $M/tools/camtest.py --out $O "key DOWN" "sleep 0.4" "key DOWN" "sleep 0.4" "key DOWN" "sleep 0.4" "key SHUTTER" "sleep 1.5" "key SHUTTER" 2>&1 | tail -1
for i in $(seq 15); do sleep 1; ioreg -p IOUSB -l -w0 | grep -q '"idProduct" = 13081' && { sleep 1; echo probe up; exit 0; }; done
echo "probe did not come up"; exit 1
