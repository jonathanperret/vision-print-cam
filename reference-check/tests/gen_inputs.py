#!/usr/bin/env python3
"""Inputs for camera.S: the sensor table, copied out of docs/hardware/camera/sensors.md, and a scene."""
import os
from PIL import Image, ImageDraw
here = os.path.dirname(os.path.abspath(__file__))
os.chdir(here); os.makedirs("build", exist_ok=True)
doc = open("../../docs/hardware/camera/sensors.md").read()
t = doc.split("## The register table")[1].split("```")[1].split()
assert len(t) == 2 * 349
open("sensor_table.inc", "w").write("".join(
    "    .byte " + ", ".join("0x" + x for x in t[i:i + 16]) + "\n" for i in range(0, len(t), 16)))
im = Image.new("RGB", (640, 480), (40, 40, 120)); d = ImageDraw.Draw(im)
d.rectangle([40, 40, 280, 200], fill=(220, 30, 30)); d.ellipse([320, 120, 600, 420], fill=(30, 200, 60))
d.rectangle([80, 300, 240, 440], fill=(240, 240, 240)); d.line([0, 0, 639, 479], fill=(255, 255, 0), width=8)
im.save("build/scene.ppm")
