#!/usr/bin/env python3
"""Settings, "Calibrate keys": an owner of a camera with other values goes through it in the emulator (another key first), tries three keys at once
and leaves with POWER. Checks the log and the card. Pictures and log in emu-out/keys-*. Run by run_emu_checks.sh."""
import os
from pathlib import Path
os.chdir(Path(__file__).resolve().parent.parent)
import subprocess, sys
S='emu-out'
k=[]
def key(t,n,d=.1): k.extend(['--key',f'{t:.2f}:{n}:{d}'])
t=3
for i in range(5): key(t,'DOWN'); t+=.25
key(t,'SHUTTER'); t+=.6
for i in range(3): key(t,'UP'); t+=.3
shots=[(t+.1,'list')]; t+=.3
key(t,'SHUTTER',.1); t+=.8
for i,ks in enumerate([('UP',),('DOWN',),('BACK',),('M',),('PRINT',),('SHUTTER',),('UP','M'),('UP','BACK'),('UP','PRINT'),('UP','DOWN')]):
    if i==0: key(t,'M',.5); shots.append((t+.4,'odd')); t+=.8
    for j,n in enumerate(ks): key(t+.1*j,n,2.1-.1*j)
    if i in(0,5,6): shots.append((t+1.2,f'step{i+1}'))
    t+=2.6
t+=.5; key(t,'UP',2); key(t+.3,'M',1.5); key(t+.7,'PRINT',.8); shots.append((t+1.2,'try')); t+=2.5
key(t,'POWER',.15); shots.append((t+1,'back')); t+=1.2
key(t,'BACK',.1); shots.append((t+.8,'menu')); t+=1
a=['../../emu/target/release/vpcemu','build/camera.elf','--timer3','--te-ms','16.7','--sensors','--dvp','--adc1','812','--sd',S+'/card-keys.img','--sd-out',S+'/card-keys-after.img','--seconds',f'{t:.1f}']
for n,v in dict(UP=133,DOWN=915,BACK=512,M=705,PRINT=787.1,SHUTTER=254).items(): a+=['--key-value',f'{n}={v}']
for at,n in shots: a+=['--shot',f'{at:.2f}:{S}/keys-{n}.png']
r=subprocess.run(a+k,capture_output=True,text=True,errors='replace'); open(S+'/keys.log','w').write(r.stderr+r.stdout)

log, card = r.stderr + r.stdout, open(S+'/card-keys-after.img', 'rb').read()
wanted = dict(UP=133, DOWN=915, BACK=512, M=705, PRINT=787.1, SHUTTER=254)
problems = [f'keys: {n} not on the card as {v}' for n, v in wanted.items() if not any(f'{n}={v + d / 10:.1f}\n'.encode() in card for d in range(-2, 3))]
problems += [f'keys: {n} not on the card' for n in ('UP+M', 'UP+BACK', 'UP+PRINT', 'UP+DOWN') if f'{n}=1'.encode() not in card]
problems += [f'keys: no "{w}" in the log' for w in ('keys: step 10 read', 'keys: saved Ok', 'keys: 0101001', 'page menu') if w not in log]
print(*problems or ['keys: as expected'], sep='\n')
sys.exit(bool(problems))
