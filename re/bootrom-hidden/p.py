import sys, os
sys.path.insert(0, os.path.abspath(os.path.dirname(os.path.abspath(__file__))+'/../../tools'))
from romprobe import *
# REQ, RES, probe_return, selftest_fn of rust-sdk/romprobe/build/romprobe.elf as committed (build 385cb75c8b13fb09): from its symbols, or from the 'ROMPROBE: req ...' log line
ADDR=(0x0200e084,0x0200dfa0,0x020001c0,0x0200033c)
def probe(): return Probe(addresses=ADDR)
