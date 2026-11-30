#!/usr/bin/env python3
"""Packs render_sc.py v2's output into crates/lg-app/assets/smartcontrols: each knob's 64-frame strip
as an 8 x 8 grid (2x and a half-size 1x), the lamps and switches as they are, the grains under hi/.
    python3 tool/smartcontrols/pack_v2.py <work folder>"""
import os, sys
from PIL import Image
HERE = os.path.dirname(os.path.abspath(__file__))
A = os.path.join(HERE, '..', '..', 'crates', 'lg-app', 'assets', 'smartcontrols')
work = sys.argv[1]
for d in ('1x', '2x', 'hi'):
    os.makedirs(os.path.join(A, d), exist_ok=True)
def save(im, name):
    im.save(os.path.join(A, '2x', name + '.png'), optimize=True)
    im.resize((im.width // 2, im.height // 2), Image.LANCZOS).save(os.path.join(A, '1x', name + '.png'), optimize=True)
for nm in ('gold2', 'ep2', 'wood2', 'big2', 'mb2', 'ms2', 'b3k2', 'clav2', 'ed2', 'mel2', 'mst2', 'chk2', 'cba2'):
    s = Image.open(os.path.join(work, nm + '.png'))
    n = 64; w = s.width // n; h = s.height
    g = Image.new('RGBA', (w * 8, h * 8))
    for i in range(n):
        g.paste(s.crop((i * w, 0, (i + 1) * w, h)), ((i % 8) * w, (i // 8) * h))
    save(g, nm)
for nm in ('jewel_amber_on', 'jewel_amber_off', 'tog2_up', 'tog2_down'):
    save(Image.open(os.path.join(work, nm + '.png')), nm)
for nm in ('brushed', 'wood', 'lacquer'):
    Image.open(os.path.join(work, f'tex2_{nm}.png')).save(os.path.join(A, 'hi', f'tex2_{nm}.png'), optimize=True)
print('packed')
