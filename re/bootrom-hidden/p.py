import sys, os
sys.path.insert(0, os.path.abspath(os.path.dirname(os.path.abspath(__file__))+'/../../tools'))
from romprobe import *
# REQ, RES, probe_return, selftest_fn of each build of rust-sdk/romprobe/build/romprobe.elf, from its 'ROMPROBE: req ...' log line (run it in the emulator)
ADDRESSES={'385cb75c8b13fb09':(0x0200e084,0x0200dfa0,0x020001c0,0x0200033c),
           'd1d54ff755a39b4d':(0x0200f004,0x0200ef20,0x020001c0,0x0200033c)}
def probe():
    c=apxd.client(); build=c.info().get('build_id')
    if build not in ADDRESSES: c.transport.close(); raise RuntimeError(f'build {build}: not a ROM probe whose addresses are in p.py')
    return Probe(c,ADDRESSES[build])
