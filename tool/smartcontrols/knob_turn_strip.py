#!/usr/bin/env python3
"""Composites each split knob (split_v2.py) at values 0, .25, .5, .75, 1 as scart::knob does, checks
that every pixel outside the turning layer's footprint is identical across the five values and that
value 0.5 matches the old crossfade, and writes the strip.
    python3 tool/smartcontrols/knob_turn_strip.py <out.png>"""
import os, sys
import numpy as np
from PIL import Image
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from split_v2 import A, KNOBS, frames, premul  # noqa: E402

VALS = (0.0, 0.25, 0.5, 0.75, 1.0)


def rot(im, deg):
    # clockwise turn about the centre (PIL turns counter-clockwise)
    return np.asarray(im.rotate(-deg, resample=Image.BICUBIC)).astype(np.float64) / 255.0


def comp(nm, v):
    s = premul(np.asarray(Image.open(os.path.join(A, '2x', nm + '_s.png')).convert('RGBA')))
    p = Image.open(os.path.join(A, '2x', nm + '_p.png')).convert('RGBA')
    q = premul((rot(p, (v - 32 / 63) * 300) * 255).round())
    return q + (1 - q[..., 3:4]) * s, q[..., 3]


rows, bad = [], []
for nm in KNOBS:
    outs = [comp(nm, v if v != 0.5 else 32 / 63) for v in VALS]
    foot = np.zeros(outs[0][1].shape, bool)
    for _, a in outs:
        foot |= a > 0
    ref = outs[0][0]
    diff = max(np.abs(o[0] - ref)[~foot].max() for o in outs)
    g = premul(np.asarray(Image.open(os.path.join(A, '2x', nm + '.png')).convert('RGBA')))
    f = frames(g)
    old = f[32]  # parts_v6 measures frame 32 at value 0.5
    over = lambda o, gr: o[..., :3] + (1 - o[..., 3:4]) * gr  # on a dark and on a light panel
    d = np.maximum(np.abs(over(outs[2][0], 40 / 255) - over(old, 40 / 255)), np.abs(over(outs[2][0], 200 / 255) - over(old, 200 / 255))).max(-1) * 255
    d05, n05 = d.max(), int((d > 3).sum())
    print(f'{nm:6s} static outside pointer: max diff {diff * 255:.2f}/255  value 0.5 vs before, on a panel: max {d05:.2f}/255, {n05} px over 3')
    if diff > 0 or n05 > 0.002 * d.size:
        bad.append(nm)
    row = []
    for o, _ in outs:
        a = o[..., 3:4]
        rgb = o[..., :3] + (1 - a) * (40 / 255)  # over the panel grey
        row.append((np.clip(rgb, 0, 1) * 255).astype(np.uint8))
    h = max(r.shape[0] for r in row)
    rows.append(np.concatenate(row, 1))
W = max(r.shape[1] for r in rows)
sheet = np.full((sum(r.shape[0] for r in rows), W, 3), 40, np.uint8)
y = 0
for r in rows:
    sheet[y:y + r.shape[0], :r.shape[1]] = r
    y += r.shape[0]
Image.fromarray(sheet).save(sys.argv[1])
print('FAIL ' + ' '.join(bad) if bad else 'ok')
