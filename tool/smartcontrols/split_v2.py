#!/usr/bin/env python3
"""Splits each packed v2 knob (8 x 8 grid of 64 turn frames) into a static layer and a turning layer,
so the shadow, the highlights / sheen and the rim shading stay still while the knob turns (as in Logic):
  <name>_s.png  static: the per-pixel median over all 64 frames (the pointer, its shadow and the
                turning texture move, so the median leaves only what does not turn)
  <name>_p.png  turning: the pointer (and whatever else differs from the static layer) at frame 32,
                with the least alpha that puts the value-0.5 picture back over the static layer;
                scart::knob draws it rotated by (v - 32/63) * 300 degrees.
Run after pack_v2.py:  python3 tool/smartcontrols/split_v2.py"""
import os
import numpy as np
from PIL import Image
HERE = os.path.dirname(os.path.abspath(__file__))
A = os.path.join(HERE, '..', '..', 'crates', 'lg-app', 'assets', 'smartcontrols')
KNOBS = ('gold2', 'ep2', 'wood2', 'big2', 'mb2', 'ms2', 'b3k2', 'clav2', 'ed2', 'mel2', 'mst2', 'chk2', 'cba2')


def frames(g):
    w, h = g.shape[1] // 8, g.shape[0] // 8
    return np.stack([g[(i // 8) * h:(i // 8 + 1) * h, (i % 8) * w:(i % 8 + 1) * w] for i in range(64)])


def premul(x):
    x = x.astype(np.float64) / 255.0
    x[..., :3] *= x[..., 3:4]
    return x


def unpremul(x):
    a = x[..., 3:4]
    rgb = np.where(a > 1e-6, x[..., :3] / np.maximum(a, 1e-6), 0)
    return (np.clip(np.concatenate([rgb, a], -1), 0, 1) * 255 + 0.5).astype(np.uint8)


def split(nm, scale):
    g = np.asarray(Image.open(os.path.join(A, scale, nm + '.png')).convert('RGBA'))
    f = premul(frames(g))
    s = np.median(f, axis=0)
    # only what every frame covers is static (a scalloped or pointed skirt turns with its outline)
    lo = f[..., 3].min(0)
    s *= (np.minimum(lo, s[..., 3]) / np.maximum(s[..., 3], 1e-6))[..., None]
    # frame 32 (pointer 2.38 degrees right of up; scart::knob turns the layer from there)
    m = f[32].copy()
    # least alpha a with m = c + (1 - a) s and 0 <= c <= a (premultiplied), per channel
    TOL = 0.5 / 255  # an 8-bit step either way is not worth a turning pixel
    need = np.zeros(s.shape[:2])
    for ch in range(4):
        up = (m[..., ch] - s[..., ch] - TOL) / np.maximum(1 - s[..., ch], 1e-6)  # brighter than the static layer
        dn = (s[..., ch] - m[..., ch] - TOL) / np.maximum(s[..., ch], 1e-6)      # darker
        need = np.maximum(need, np.where(m[..., ch] > s[..., ch], up, dn))
    a = np.clip(need, 0, 1)
    # where no single alpha fits (darker colour but no more coverage) the pixel turns as a whole
    clash = a + (1 - a) * s[..., 3] > m[..., 3] + 3 / 255
    s[clash] = 0
    a[clash] = m[..., 3][clash]
    c = np.clip(m - (1 - a[..., None]) * s, 0, None)
    c[..., 3] = a
    c[..., :3] = np.minimum(c[..., :3], a[..., None])
    Image.fromarray(unpremul(s)).save(os.path.join(A, scale, nm + '_s.png'), optimize=True)
    Image.fromarray(unpremul(c)).save(os.path.join(A, scale, nm + '_p.png'), optimize=True)


if __name__ == '__main__':
    for nm in KNOBS:
        for sc in ('2x', '1x'):
            split(nm, sc)
    print('split')
