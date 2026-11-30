# Bramble's own Monk strip: 30 frames (5 columns x 6 rows, column-major), 314 px columns, 311 px frames.
# 0..5 idle (5 = hold, 2 = blink, 0/1/3/4 small shuffles), 6..29 singing from "oo" to "ah" to "ee".
import sys
from PIL import Image, ImageDraw
S = 4  # supersampling
CW, FH, ROWS, N = 314, 311, 6, 30
BG = (38, 42, 48); HOOD = (112, 78, 52); HOOD_D = (84, 57, 38); SKIN = (236, 196, 160)
EYE = (40, 32, 28); MOUTH = (92, 30, 34); TONGUE = (196, 92, 96); CHEEK = (232, 160, 140)

def frame(k):
    im = Image.new("RGB", (FH * S, FH * S), BG); d = ImageDraw.Draw(im)
    c = FH * S / 2
    def E(x0, y0, x1, y1, f): d.ellipse([c + x0 * S, c + y0 * S, c + x1 * S, c + y1 * S], fill=f)
    # robe shoulders and hood
    d.pieslice([c - 150 * S, c + 70 * S, c + 150 * S, c + 330 * S], 180, 360, fill=HOOD_D)
    E(-120, -135, 120, 125, HOOD)
    E(-82, -88, 82, 98, SKIN)
    # hood rim shading over the brow
    d.chord([c - 100 * S, c - 125 * S, c + 100 * S, c - 20 * S], 200, 340, fill=HOOD)
    blink = k == 2
    look = {0: -6, 1: 6, 3: 0, 4: 0}.get(k, 0)
    lift = 3 if k == 4 else 0
    for ex in (-32, 32):
        if blink:
            d.line([c + (ex - 12) * S, c - 18 * S, c + (ex + 12) * S, c - 18 * S], fill=EYE, width=5 * S)
        else:
            E(ex - 9 + look, -28 - lift, ex + 9 + look, -8 - lift, EYE)
    E(-62, 14, -40, 30, CHEEK); E(40, 14, 62, 30, CHEEK)
    if k < 6:
        d.arc([c - 22 * S, c + 28 * S, c + 22 * S, c + 52 * S], 20, 160, fill=MOUTH, width=5 * S)
    else:
        v = (k - 6) / 23.0  # 0 = "oo", 0.5 = "ah", 1 = "ee"
        if v < 0.5:
            t = v / 0.5; w = 14 + 16 * t; h = 16 + 26 * t
        else:
            t = (v - 0.5) / 0.5; w = 30 + 22 * t; h = 42 - 26 * t
        E(-w, 48 - h / 2, w, 48 + h / 2, MOUTH)
        if h > 20:
            E(-w * 0.6, 48 + h / 2 - h * 0.35, w * 0.6, 48 + h / 2 - 2, TONGUE)
    return im.resize((FH, FH), Image.LANCZOS)

strip = Image.new("RGB", (CW * 5, FH * ROWS), BG)
for k in range(N):
    col, row = k // ROWS, k % ROWS
    strip.paste(frame(k), (col * CW, row * FH))
strip.save(sys.argv[1], optimize=True)
