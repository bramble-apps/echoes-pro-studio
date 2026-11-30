#!/usr/bin/env python3
"""Packs the pedal art for Studio: python3 pack_assets.py <work folder> <baked folder> <assets folder>

- bodies/<id>.jpg: each pedal's baked enclosure (premultiplied over black, from bake_server.py)
  and <id>_text.png for the wah treadles' printed word, copied as they are;
- mask_<n|w|r>.png: the enclosure's outline (alpha of the shade map), grey, at 2x;
- shadow_<n|w|r>.png: the enclosure's cast shadow (alpha), grey, at 2x;
- parts/<name>.png: the part sprites, from render_pedal.py's 3x down to 2x."""
import os, shutil, sys
from PIL import Image

WORK, BAKED, ASSETS = sys.argv[1:4]
os.makedirs(os.path.join(ASSETS, "bodies"), exist_ok=True)
os.makedirs(os.path.join(ASSETS, "parts"), exist_ok=True)
for f in sorted(os.listdir(BAKED)):
    shutil.copy(os.path.join(BAKED, f), os.path.join(ASSETS, "bodies", f))
SIZES = {"n": ("body", 280, 440), "w": ("bodyw", 452, 372), "r": ("bodyr", 420, 432)}
for k, (im, w, h) in SIZES.items():
    for src, dst in (("_shade", "mask_"), ("_shadow", "shadow_")):
        a = Image.open(os.path.join(WORK, im + src + ".png")).getchannel("A").resize((w * 2, h * 2), Image.LANCZOS)
        a.save(os.path.join(ASSETS, dst + k + ".png"), optimize=True)
PARTS = ["foot_up", "foot_down", "pad_up", "pad_down", "knob_black", "knob_cream", "knob_chrome", "knob_silver", "knob_trim",
         "chick_cream", "chick_black", "tog_up", "tog_down", "tog_mid", "tog_left", "tog_right", "rock_l", "rock_r",
         "slot2", "slot3", "thumb", "fslot", "fcap", "btn_up", "btn_down", "screw", "treadle_k", "treadle_s"] + \
        [f"led_{c}_{s}" for c in ("red", "green", "amber", "blue", "yellow") for s in ("on", "off")]
for n in PARTS:
    p = Image.open(os.path.join(WORK, n + ".png"))
    p.resize((p.width * 2 // 3, p.height * 2 // 3), Image.LANCZOS).save(os.path.join(ASSETS, "parts", n + ".png"), optimize=True)
