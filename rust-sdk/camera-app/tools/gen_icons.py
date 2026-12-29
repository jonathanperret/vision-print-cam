#!/usr/bin/env python3
"""Write ../src/icons.rs: the menu's and settings' pictures, our own drawings, supersampled and smoothed, 2 bits a pixel.
    python3 tools/gen_icons.py        needs Pillow; run it only to change a drawing"""
import math
from pathlib import Path
from PIL import Image, ImageDraw
N = 480
def new(): im = Image.new('L', (N, N), 0); return im, ImageDraw.Draw(im)
def rr(d, b, r, f=255): d.rounded_rectangle([v*N/100 for v in b], r*N/100, fill=f)
def el(d, c, r, f=255): d.ellipse([(c[0]-r)*N/100, (c[1]-r)*N/100, (c[0]+r)*N/100, (c[1]+r)*N/100], fill=f)
def poly(d, p, f=255): d.polygon([(x*N/100, y*N/100) for x, y in p], fill=f)
def line(d, p, w, f=255):
    d.line([(x*N/100, y*N/100) for x, y in p], fill=f, width=int(w*N/100), joint='curve')
    for q in (p[0], p[-1]): el(d, q, w/2, f)
def camera(d):
    rr(d,(30,14,62,34),7); rr(d,(4,26,96,86),14); el(d,(50,56),23,0); el(d,(50,56),15); el(d,(44,50),4,0); el(d,(82,39),5,0)
def video(d):
    rr(d,(4,26,66,76),13); poly(d,[(70,44),(96,28),(96,74),(70,58)]); el(d,(21,42),7,0)
def play(d):
    el(d,(50,50),46); poly(d,[(38,28),(76,50),(38,72)],0)
def gear(d):
    for k in range(8):
        a=k*math.pi/4; line(d,[(50,50),(50+38*math.cos(a),50+38*math.sin(a))],17)
    el(d,(50,50),33); el(d,(50,50),14,0)
def usb(d):
    line(d,[(50,18),(50,82)],9); poly(d,[(50,2),(36,24),(64,24)]); el(d,(50,85),11)
    line(d,[(50,66),(24,50),(24,38)],8); el(d,(24,36),9); line(d,[(50,56),(76,42),(76,32)],8); rr(d,(68,20,84,36),2)
def webcam(d):
    el(d,(50,40),36); el(d,(50,40),23,0); el(d,(50,40),13); el(d,(45,35),4,0); line(d,[(50,76),(50,86)],11); rr(d,(20,84,80,96),6)
def printer(d):
    rr(d,(26,6,74,36),4); rr(d,(6,32,94,74),10); rr(d,(24,58,76,94),3,0); rr(d,(30,62,70,90),3); line(d,[(38,70),(62,70)],5,0); line(d,[(38,80),(56,80)],5,0); el(d,(80,44),5,0)
def dots(d):
    for i in range(3):
        for j in range(3): el(d,(20+30*i,20+30*j),13-3*((i+j)/2))
def drop(d):
    poly(d,[(50,4),(78,55),(22,55)]); el(d,(50,62),31); el(d,(40,66),8,0)
def calendar(d):
    rr(d,(8,16,92,92),10); rr(d,(16,38,84,84),3,0); line(d,[(30,8),(30,26)],9); line(d,[(70,8),(70,26)],9)
    for i in range(3):
        for j in range(2): rr(d,(24+20*i,46+19*j,36+20*i,58+19*j),2)
def speech(d):
    rr(d,(6,12,94,72),18); poly(d,[(24,68),(20,94),(48,70)])
    for x in (30,50,70): el(d,(x,42),7,0)
def moon(d):
    el(d,(48,52),42); el(d,(68,36),34,0)
def power(d):
    el(d,(50,54),42); el(d,(50,54),28,0); rr(d,(38,0,62,48),0,0); line(d,[(50,10),(50,48)],13)
def loop(d):
    el(d,(50,52),40); el(d,(50,52),26,0); poly(d,[(50,52),(100,10),(100,52)],0); poly(d,[(62,30),(96,48),(96,10)])
def speaker(d):
    poly(d,[(6,36),(26,36),(50,14),(50,86),(26,64),(6,64)])
    for r in (22,38):
        d.arc([(50-r)*N/100,(50-r)*N/100,(50+r)*N/100,(50+r)*N/100],-45,45,fill=255,width=int(8*N/100))
def card(d):
    poly(d,[(34,6),(84,6),(84,94),(16,94),(16,24)])
    for x in (40,52,64): rr(d,(x,14,x+7,34),2,0)
def reset(d):
    el(d,(50,52),40); el(d,(50,52),26,0); poly(d,[(50,52),(0,10),(0,52)],0); poly(d,[(38,30),(4,48),(4,10)])
def clock(d):
    el(d,(50,50),46); el(d,(50,50),34,0); line(d,[(50,50),(50,26)],9); line(d,[(50,50),(68,60)],9)
def bell(d):
    el(d,(50,14),9); el(d,(50,44),30); poly(d,[(20,44),(20,66),(8,78),(92,78),(80,66),(80,44)]); el(d,(50,84),11)
def infinity(d):
    for c in (28,72): el(d,(c,50),26); el(d,(c,50),13,0)
def computer(d):
    rr(d,(6,10,94,70),10); rr(d,(16,20,84,60),2,0); rr(d,(42,68,58,84),0); rr(d,(24,82,76,92),5)
def sun(d):
    # half light, half dark: what an HDR photo is made of
    for k in range(8):
        a=k*math.pi/4; line(d,[(50+36*math.cos(a),50+36*math.sin(a)),(50+43*math.cos(a),50+43*math.sin(a))],9)
    el(d,(50,50),26); d.pieslice([32*N/100,32*N/100,68*N/100,68*N/100],-90,90,fill=0)
def games(d):
    rr(d,(2,28,98,76),24); el(d,(20,70),18); el(d,(80,70),18)
    rr(d,(18,47,42,55),2,0); rr(d,(26,39,34,63),2,0); el(d,(66,56),7,0); el(d,(80,44),7,0)
def apps(d):
    for x,y in ((6,6),(54,6),(6,54)): rr(d,(x,y,x+40,y+40),11)
    el(d,(74,74),22)
def firework(d):
    for k in range(12):
        a=k*math.pi/6; far=44 if k%2 else 36
        line(d,[(50+16*math.cos(a),50+16*math.sin(a)),(50+far*math.cos(a),50+far*math.sin(a))],6)
        if k%2: el(d,(50+far*math.cos(a),50+far*math.sin(a)),6)
    el(d,(50,50),7)
ICONS=[('Camera',camera),('Video',video),('Play',play),('Gear',gear),('Usb',usb),('Webcam',webcam),('Computer',computer),('Printer',printer),('Dots',dots),('Drop',drop),
    ('Calendar',calendar),('Infinity',infinity),('Speech',speech),('Moon',moon),('Power',power),('Speaker',speaker),('Clock',clock),('Card',card),('Reset',reset),('Apps',apps),('Games',games),('Bell',bell),('Sun',sun),('Firework',firework)]
def pack(im,w):
    im=im.resize((w,w),Image.LANCZOS); bits=[]
    for y in range(w):
        row=[(im.getpixel((x,y))*3+127)//255 for x in range(w)]+[0,0,0]
        bits+=[row[x]|row[x+1]<<2|row[x+2]<<4|row[x+3]<<6 for x in range(0,w,4)]
    return bits
out=['//! Made by ../tools/gen_icons.py: our own drawings, smooth, coverage 0..3, four pixels a byte.',
     '/// `Games` waits for its tile.', '#[allow(dead_code)]',
     '#[derive(Clone, Copy)]','pub enum Picture {']+[f'    {n},' for n,_ in ICONS]+['}']
for size in (24,48):
    all_=[]
    for _,f in ICONS:
        im,d=new(); f(d); all_.append(pack(im,size))
    out.append(f'pub static SIZE_{size}: [[u8; {len(all_[0])}]; {len(all_)}] = {all_};')
open(Path(__file__).resolve().parent.parent/'src/icons.rs','w').write('\n'.join(out)+'\n')
