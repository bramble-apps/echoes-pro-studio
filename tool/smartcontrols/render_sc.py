#!/usr/bin/env python3
"""Renders Studio's Smart Controls hardware: our own 3D geometry through the pedals' ray marcher
(tool/pedals/render_pedal.py: same lights, materials and soft shadows), seen from straight above
as Logic's Smart Controls panels are. Nothing is taken from Apple's art: the shapes are written
here from the layout of Logic's panels (a big black knob with a raised bar between two grooves,
a bat toggle in a hex nut, round LEDs, drawbar tabs, fader caps, buttons) and the panel
surfaces are procedural noise.

  python3 tool/smartcontrols/render_sc.py <work folder>      (a few minutes; 2 processes)
  python3 tool/smartcontrols/render_sc.py <work folder> pack crates/lg-app/assets/smartcontrols

writes 2x sprites (2 px per point) into the work folder; `pack` copies them to assets/…/2x and a
half-size copy to …/1x. Sizes (half width, half height in points, frames) are in
crates/lg-app/src/scart.rs's PARTS; keep both in step."""
import os, sys
import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', 'pedals'))
_argv = sys.argv
sys.argv = [_argv[0], '-']          # (render_pedal renders what its argv names: nothing here)
import render_pedal as rp
sys.argv = _argv
rp.K = -0.03                         # from straight above, a hair towards the player
f32 = np.float32
cyl, rrect, slab = rp.cyl, rp.rrect, rp.slab

NF = 30                              # big knob frames over 180 degrees (its top repeats every half turn)
S, SS = 4, 2                         # 4 px per point rendered, 2x supersampled: 2 px per point out


# ---- the big Smart Controls knob: a black disc, a raised bar across it between two grooves
def big_h(a, R=26.0):
    def hf(x, y):
        r = np.hypot(x, y)
        w = x * np.cos(a) + y * np.sin(a)          # across the bar
        base = cyl(r, R, 12.0, 1.6, 0.5)
        top = r < R - 1.6
        bar = np.where(top & (np.abs(w) < 0.36 * R), 0.5, 0.0)
        groove = np.where(top & (np.abs(np.abs(w) - 0.36 * R) < 1.2), -4.0, 0.0)
        return (base + bar + groove).astype(f32)
    return hf


def big_m(a, R=26.0):
    def m(x, y, z):
        w = x * np.cos(a) + y * np.sin(a); r = np.hypot(x, y)
        bar = (np.abs(w) < 0.36 * R) & (r < R - 1.6)
        gr = (np.abs(np.abs(w) - 0.36 * R) < 0.8) & (r < R - 1.6)
        alb = np.where(bar[..., None], np.array((0.012, 0.012, 0.013), f32), np.array((0.005, 0.005, 0.006), f32))
        return dict(metal=False, albedo=alb, spec=0.30, f0=0.04, rr=np.where(bar, 0.07, 0.08), rt=np.where(bar, 0.03, 0.08), mul=np.where(gr, 0.25, 1.0))
    return m


# ---- the small knob (synth / keyboard panels): knurled black skirt, flat satin top
def small_h(x, y, R=19.0):
    r = np.hypot(x, y); th = np.arctan2(y, x)
    rk = R + 0.45 * np.cos(40 * th)
    return np.maximum(cyl(r * R / rk, R, 10.0, 1.4, 0.4), cyl(r, R + 1.8, 2.0, 0.7, 0.4)).astype(f32)


def small_m(x, y, z):
    r = np.hypot(x, y); top = (r < 16.5) & (z > 8.5)
    return dict(metal=False, albedo=(0.022, 0.022, 0.025), spec=0.45, f0=0.05, rr=np.where(top, 0.10, 0.06), rt=np.where(top, 0.03, 0.06), mul=1 + 0.04 * np.sin(r * 9) * top)


# ---- a chrome-capped amp knob (Guitar & Bass): black body, chrome skirt
def amp_h(x, y, R=19.0):
    r = np.hypot(x, y)
    return np.maximum(cyl(r, R, 10.0, 1.4, 0.4), cyl(r, R + 1.8, 2.0, 0.7, 0.4)).astype(f32)


def amp_m(x, y, z):
    r = np.hypot(x, y); cap = (r < 15.0) & (z > 8.5)
    return dict(metal=~cap, albedo=(0.015, 0.015, 0.017), spec=0.4, f0=np.where(cap, 0.05, 1.0), rr=np.where(cap, 0.08, 0.03), rt=np.where(cap, 0.03, 0.012), tint=(0.70, 0.70, 0.72))


# ---- drawbar tab (seen from the front: a rounded block with a finger dip)
def tab_h(x, y):
    d = rrect(x, y, 9.5, 12.0, 3.5)
    return (slab(d, 7.0, 2.2, 0.4) - np.where(d < -2.0, 1.2 * np.exp(-(y / 5.0) ** 2), 0)).astype(f32)


def tab_m(col):
    def m(x, y, z):
        return dict(metal=False, albedo=np.array(col, f32), f0=0.05, rr=0.05, rt=0.05, spec=0.8)
    return m


# ---- fader cap: a grey ridged cap with a white line
def cap_h(x, y):
    d = rrect(x, y, 11.0, 16.0, 2.5)
    ribs = np.where(d < -1.5, 0.35 * np.cos(y * 1.6) * (np.abs(y) > 2.0), 0)
    return (slab(d, 8.0, 1.6, 0.4) + ribs - np.where((np.abs(y) < 0.8) & (d < -1.0), 0.4, 0)).astype(f32)


def cap_m(x, y, z):
    line = ((np.abs(y) < 0.8) & (rrect(x, y, 11.0, 16.0, 2.5) < -1.0))[..., None]
    return dict(metal=False, albedo=np.where(line, np.array((0.85, 0.85, 0.85), f32), np.array((0.20, 0.20, 0.21), f32)), f0=0.05, rr=0.05, rt=0.05, spec=0.6)


def led_h(x, y):   # a bare glossy dome (no bezel), as the panels' LEDs
    r = np.hypot(x, y)
    return np.where(r < 7.5, 0.6 + 4.0 * np.sqrt(np.clip(1 - (r / 7.5) ** 2, 0, 1)), 0).astype(f32)


def led_m(c, on):   # a glossy lens, lit from inside when on (brighter than the pedals' LEDs: Logic's panels glow)
    c = np.array(c, f32)
    def m(x, y, z):
        r = np.hypot(x, y); lens = (r < 7.6)[..., None]
        glow = (0.35 + 0.8 * np.exp(-((x) ** 2 + (y - 1.2) ** 2) / 9.0))[..., None] * c * (1.0 if on else 0.0)
        return dict(metal=False, albedo=np.where(lens, c * (0.6 if on else 0.08), 0), f0=0.06, rr=0.03, rt=0.03, emis=np.where(lens, glow, 0))
    return m


# ---- the XY pad: a dark satin floor sunk into a low rim (stretched to the pad's size; square)
def pad_h(x, y):
    d = rrect(x, y, 50.0, 50.0, 7.0)
    rim = slab(d, 1.6, 0.8, 0.5)
    return np.where(d < -2.2, 0.5 + 0.08 * (1 - ((x / 50) ** 2 + (y / 50) ** 2)), rim).astype(f32)


def pad_m(x, y, z):
    floor = rrect(x, y, 50.0, 50.0, 7.0) < -2.2
    return dict(metal=False, albedo=np.where(floor[..., None], np.array((0.008, 0.009, 0.011), f32), np.array((0.016, 0.017, 0.019), f32)), spec=0.12, f0=0.03, rr=0.25, rt=0.25)


def glow_sprite(name, hw, core_r, col, bloom_r, bloom_a, S2=2):
    """A light drawn as smooth gradients (no rings): a lit disc with a near-white core up and to
    the left, a soft edge, and a wide faint bloom. Unpremultiplied RGBA, 2 px per point."""
    n = int(2 * hw * S2); c = (n - 1) / 2
    yy, xx = np.mgrid[0:n, 0:n].astype(f32)
    x = (xx - c) / S2; y = (yy - c) / S2; r = np.hypot(x, y)
    col = np.array(col, f32)
    disc = np.clip((core_r - r) / 0.6 + 0.5, 0, 1)                                   # 1.2 px soft edge
    hot = np.exp(-((x + 0.28 * core_r) ** 2 + (y + 0.32 * core_r) ** 2) / (0.30 * core_r) ** 2)
    shade = 0.78 + 0.22 * np.clip(1 - r / core_r, 0, 1)
    body = col * shade[..., None]
    body = body + (1 - body) * (0.85 * hot)[..., None]                                # towards white in the core
    bloom = bloom_a * np.exp(-(np.clip(r - core_r * 0.8, 0, None) / bloom_r) ** 2)
    a = np.clip(disc + bloom * (1 - disc), 0, 1)
    rgb = (body * disc[..., None] + col * (bloom * (1 - disc))[..., None]) / np.maximum(a, 1e-4)[..., None]
    im = np.dstack([np.clip(rgb, 0, 1), a])
    Image.fromarray((im * 255 + 0.5).astype(np.uint8), 'RGBA').save(name + '.png')


def bloom_under(name, col, bloom_r, bloom_a, S2=2):
    """Lays a smooth bloom of `col` under a rendered lit LED (no rings)."""
    im = np.asarray(Image.open(name + '.png').convert('RGBA'), f32) / 255
    n = im.shape[0]; c = (n - 1) / 2
    yy, xx = np.mgrid[0:n, 0:im.shape[1]].astype(f32)
    r = np.hypot(xx - c, yy - c) / S2
    b = bloom_a * np.exp(-(np.clip(r - 6.5, 0, None) / bloom_r) ** 2)
    a0 = im[..., 3:4]; col = np.array(col, f32)
    a = a0 + b[..., None] * (1 - a0)
    rgb = (im[..., :3] * a0 + col * b[..., None] * (1 - a0)) / np.maximum(a, 1e-4)
    Image.fromarray((np.dstack([rgb, a]).clip(0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA').save(name + '.png')


# =============================================================================================
# v2 parts (2026-11-24, the user's review of batch 1): every knob, switch and lamp is a 3D render
# through the pedals' ray marcher under its one light rig (key light upper left, soft fill, the
# strip's rim), rendered at 8 px per point and box-filtered to 2 px per point (4x supersampling),
# a knob's turn as 64 frames over its 300 degree travel. Sizes in points as measured in the
# Mac's captures (mac-sc/), materials matched to the captures' sampled values.
S2X, SS2X, NF2 = 8, 4, 64
TRAVEL = np.radians(300.0)


def turn(i, n=NF2):
    """Frame i's pointer angle (radians, clockwise from up): -150 ... +150 degrees."""
    return -TRAVEL / 2 + TRAVEL * i / (n - 1)


def along(x, y, a):
    """(along the pointer, across it) for pointer angle a (clockwise from up; y down)."""
    ux, uy = np.sin(a), -np.cos(a)
    return x * ux + y * uy, -x * uy + y * ux


def fine_noise(seed, n, s):
    rng = np.random.default_rng(seed)
    a = rng.normal(0, 1, (n, n)).astype(f32)
    return wrap_blur(a, s, s) / max(1e-6, float(np.abs(wrap_blur(a, s, s)).max()))


# ---- Generic Black: the gold-capped knob (cap r 20.6 spun brass, lip, knurled black ring to r
# 24.4, black skirt to r 30.2 with the white dot at r 28.2)
GOLD = dict(ssky=0.3, sbev=3.0, srough=0.15, kao=2.0, kmul=1.0, kr=25.4, lipr=23.0, nt=73, demis=0.75, kalb=0.003, conic=2.2, dr=2.1, dpos=27.9, teeth=0.6, kz=0.8, rings=0.03, tint=(0.67, 0.54, 0.22), lip=0.16, skirt=0.003, sspec=0.3, kspec=0.9, dspec=0.4, dot=0.97, rr=0.20, rt=0.006, stk=1.4, stw=0.9, hc=0.3)
# (v4 re-measure: 73 teeth at r 23-25 (the capture's angular spectrum), black gaps by AO (kao), crests
# catching the key light: ring sd 11.5 / fine 7.3 vs Logic 12.7 / 6.4; the white dot flush
# on the skirt's centre-line (r 27.9, Logic's), r 1.95)
# (calibrated against Generic Black 8's knob at value 0.5: cap L 68 / top 80 / sides 52, ring 18,
# skirt 10, dot 73; the cap's spun sheen as the capture's fitted angular harmonics on the metal)


def gold_h(a):
    G = GOLD
    def hf(x, y):
        r = np.hypot(x, y); th = np.arctan2(y, x)
        skirt = cyl(r, 30.2, 6.0, G['sbev'], 0.6)
        kr, nt = G['kr'], G['nt']
        knurl = cyl(r * kr / (kr + G['teeth'] * np.cos(nt * th)), kr, 8.2, 0.5, 0.3) + np.where((r > G['lipr']) & (r < kr + 0.2), G['kz'] * 0.5 * (1 + np.cos(nt * th)), 0)
        lip = cyl(r, G['lipr'], 9.2, 0.6, 0.3)
        cap = np.where(r < 20.6, 9.8 + 0.25 * (1 - (r / 20.6) ** 2) + G['rings'] * np.sin(r * 30), 0)
        return np.maximum.reduce([skirt, knurl, lip, cap]).astype(f32)
    return hf


def gold_m(a):
    G = GOLD
    def m(x, y, z):
        r = np.hypot(x, y); u, w = along(x, y, a)
        cap = (r < 20.6) & (z > 9.5); lip = (r >= 20.6) & (r < G['lipr']) & (z > 8.8)
        dot = ((u - G['dpos']) ** 2 + w ** 2 < G['dr'] ** 2) & (r > G['kr'] + 0.2)
        knurl = (r >= G['lipr']) & (r < G['kr'] + 0.2)
        alb = np.where(dot[..., None], np.array((G['dot'],) * 3, f32), np.array((G['skirt'],) * 3, f32))
        tint = np.where(cap[..., None], np.array(G['tint'], f32), np.array((G['lip'],) * 3, f32))
        th = np.arctan2(x, -y)
        conic = (177.1 + 39.5 * np.cos(2 * th) - 2.5 * np.sin(2 * th) + G['hc'] * (-10.9 * np.cos(4 * th) + 8.4 * np.sin(4 * th) + 17.5 * np.cos(6 * th))) / 177.1
        # (ambient occlusion between the teeth: a gap sees little of the sky, so it goes black and only the
        # crests catch the light, as the capture's ring: crests ~50, gaps ~0)
        cav = (0.5 * (1 + np.cos(G['nt'] * np.arctan2(y, x)))) ** G['kao']
        kmul = np.where(knurl & (r > G['lipr'] + 0.4), G['kmul'] * cav, 1.0)
        return dict(sky=np.where(r > G['kr'] + 0.2, G['ssky'], 1.0), metal=cap | lip, albedo=alb, mul=np.where(cap, (1 + G['conic'] * (conic - 1)) * (1 + G['stk'] * np.exp(-(x / G['stw']) ** 2) * np.clip(np.abs(y) / 20.6 - 0.15, 0, 1) * np.where(y < 0, 1.0, 0.6)), kmul), tint=tint, f0=0.05,
                    spec=np.where(dot, G['dspec'], np.where(knurl, G['kspec'], G['sspec']))[..., None],
                    rr=np.where(cap, G['rr'], np.where(knurl, 0.03, G['srough'])), rt=np.where(cap, G['rt'], np.where(knurl, 0.03, G['srough'])),
                    emis=np.where(dot[..., None], np.array((G.get('demis', 0.0),) * 3, f32), 0))
    return m


# ---- Electric Piano: chrome-skirted knob (black leather-grained cap r 14.8, knurled black ring
# to r 20.5, a bright chrome lip to r 24.5, a conic-spun chrome skirt sloping to r 34.5, the
# pointer a black wedge on the skirt)
EP = dict(gf=1.2, rg=22.0, ga=0.35, lathe=0.0, cao=1.5, capr=15.8, capbev=1.5, t0=19.0, t1=19.2, nt=52, kao=1.5, gsky=0.09, outmul=0.4, ww=2.2, skm=2.0, mtop=1.2, sky=0.0, grough=0.02, capamp=11, capblur=3, capalb=0.0, capspec=0.32, caprough=0.004, gearalb=0.0, gearspec=2.0, teeth=0, chrome=0.38, crr=0.18, crt=0.18, hh=0.0, lp=1.1, col=0.15, wedge=0.016, capf0=0.04, gearf0=0.04)
# (v4 re-measure, 2026-11-24: insert L 15 / ring L 9.6 as Logic's 15 / 9; a pebbled near-black insert whose pits sit in
# shade (cao) and whose rim rounds over; the ring's flat top in the lip's shade (gsky), 52 teeth with AO in the gaps)
# (v4: the insert and its ring near-black as Logic's (cap L 15, ring L 9), the pebbles glinting only in
# the key light (no ambient sheen: sky 0), the ring's 54 teeth as measured)
# (calibrated against Electric Piano 8's knob at value 0.5: cap L 15 with a pebble texture, black
# ring with a scalloped edge, skirt top 71 / bottom 23 from the capture's fitted harmonics)
EP_GRAIN = None


def ep_h(a):
    E = EP
    def hf(x, y):
        global EP_GRAIN
        if EP_GRAIN is None:
            EP_GRAIN = fine_noise(21, 1024, E['capblur'])
        r = np.hypot(x, y); th = np.arctan2(y, x)
        skirt = np.where(r < 34.5, 3.0 + 8.0 * np.clip((34.5 - r) / 11.7, 0, 1), 0)
        lip = cyl(r, 23.0, 12.0, 0.8, 0.3)
        rg = E['rg']   # (the black ring's edge is a gear: scalloped against the chrome, as Logic's)
        gear = cyl(r * rg / (rg + E['ga'] * np.cos(E['nt'] * th)), rg, 14.8, E['gf'], 0.3) + np.where((r > E['t0']) & (r < E['t1']), E['teeth'] * 0.5 * (1 + np.cos(E['nt'] * th)), 0)
        gx = ((x + 40) * 16).astype(int) % 1024; gy = ((y + 40) * 16).astype(int) % 1024
        cr = E['capr']   # (the insert's top domes a little and rounds over at its rim, which catches the light)
        cap = np.where(r < cr, 15.4 + E['capamp'] * EP_GRAIN[gy, gx] - E['capbev'] * np.clip((r - cr + 1.0), 0, 1) ** 2, 0)
        return np.maximum.reduce([skirt, lip, gear, cap]).astype(f32)
    return hf


def ep_m(a):
    E = EP
    def m(x, y, z):
        r = np.hypot(x, y); u, w = along(x, y, a)
        gearm = (z > 13.0) & (r >= E['capr'] - 0.2)
        chrome = (r >= 21.0) & (r < 34.6) & ~gearm
        wedge = (u > 26.0) & (u < 34.2) & (np.abs(w) < E['ww'] * (34.2 - u) / 8.2)
        capm = r < E['capr']
        gx = ((x + 40) * 16).astype(int) % 1024; gy = ((y + 40) * 16).astype(int) % 1024
        pao = np.clip(1 + E['cao'] * EP_GRAIN[gy, gx], 0.05, 3)   # (the pebbles' pits in shade, their tops catching more light)
        tz = (r > E['t0']) & (r < E['t1'] + 0.3)
        cav = np.where(tz, (0.5 * (1 + np.cos(E['nt'] * np.arctan2(y, x)))) ** E['kao'], 1.0)   # (AO between the teeth)
        out = gearm & (r >= E['t1'] + 0.3) & (r < E['rg'] - 1.0)   # (the ring's outer foot, in the lip's shade)
        alb = np.where(capm[..., None], np.array((E['capalb'],) * 3, f32), np.where(wedge[..., None], np.array((E['wedge'],) * 3, f32), np.array((E['gearalb'],) * 3, f32)))
        th = np.arctan2(x, -y)
        sk = (113.6 + 70.9 * np.cos(th) - 2.4 * np.sin(th) + 1.5 * np.cos(2 * th) - 2.8 * np.sin(2 * th) - 1.0 * np.cos(3 * th) - 1.9 * np.sin(3 * th) + E['hh'] * (7.7 * np.cos(4 * th) + 12.6 * np.cos(5 * th) + 10.1 * np.cos(6 * th))) / 113.6
        return dict(sky=np.where(capm, E['sky'], np.where(gearm, E['gsky'], 1.0)), metal=chrome & ~wedge, albedo=alb,
                    mul=np.where(chrome, np.clip(1 + E['skm'] * (sk - 1), 0.1, E['mtop']) * (1 + E['lathe'] * np.sin(r * 2 * np.pi / E['lp'])) * (1 + E['col'] * np.clip(1 - np.abs(r - 25.0) / 2.5, 0, 1)), np.where(out, E['outmul'], np.where(capm, pao, cav))),
                    spec=np.where(capm, E['capspec'], E['gearspec'])[..., None], f0=np.where(capm, E['capf0'], np.where(gearm & ~capm, E['gearf0'], 0.05)), tint=(E['chrome'],) * 3,
                    rr=np.where(chrome, E['crr'], np.where(capm, E['caprough'], E['grough'])), rt=np.where(chrome, E['crt'], np.where(capm, E['caprough'], E['grough'])))
    return m


# ---- Vintage B3 Organ: a black bakelite knob (r 23 at its 24 scallops, a flat satin face r ~20,
# the rounded knurled edge in its own shade, a white tapered pointer inlay from r 8.5 to 21), as
# measured on the Vintage B3 Organ capture (face grey 39-41, edge 13-17 with the scallops' crests
# catching the light)
B3 = dict(sr=22.8, sh=5.0, skm=0.12, pw0=0.25, R=21.0, amp=0.3, nt=24, h=9.0, bev=1.0, dome=0.4, alb=0.012, spec=0.4, rough=0.06, kao=1.2, edge=1.4, pw=1.0, pal=0.8, sky=0.33)


def b3_h(a):
    B = B3
    def hf(x, y):
        r = np.hypot(x, y); th = np.arctan2(y, x)
        R = B['R']; rk = r * R / (R + B['amp'] * np.cos(B['nt'] * th))
        body = cyl(rk, R, B['h'], B['bev'], 0.4)                    # (the scalloped cap)
        skirt = cyl(r, B['sr'], B['sh'], 1.2, 0.4)                    # (the smooth black skirt round it)
        face = np.where(r < R - B['bev'], B['dome'] * (1 - (r / (R - B['bev'])) ** 2), 0)
        return np.maximum(body + face, skirt).astype(f32)
    return hf


def b3_m(a):
    B = B3
    def m(x, y, z):
        r = np.hypot(x, y); u, w = along(x, y, a)
        ptr = (u > 8.5) & (u < 21.0) & (np.abs(w) < B['pw0'] + B['pw'] * (21.0 - u) / 12.5)
        edge = (r > B['R'] - B['bev']) & (z > B['sh'] + 0.3)
        sk = z <= B['sh'] + 0.3
        cav = (0.5 * (1 + np.cos(B['nt'] * np.arctan2(y, x)))) ** B['kao']
        mul = np.where(sk, B['skm'], np.where(edge, B['edge'] * (0.35 + 0.65 * cav), 1.0))
        alb = np.where(ptr[..., None], np.array((B['pal'],) * 3, f32), np.array((B['alb'],) * 3, f32))
        return dict(sky=B['sky'], metal=False, albedo=alb, f0=0.04, spec=np.where(ptr, 0.3, B['spec'])[..., None], mul=np.where(ptr, 1.0, mul),
                    rr=B['rough'], rt=B['rough'])
    return m



# ---- Generic Wood: a turned, lacquered charcoal wood knob (r 25.5, rounded edge, face grain
# running along the pointer, the pointer an inlaid pale groove)
WOOD = dict(base=0.010, streak=0.035, thr=0.3, gain=1.0, spec=0.18, rough=0.14, rad=25.5, notch=0.012, edge=3.0, vw=5.5, across=0.6, along=80.0, depth=3.0, ridge=0.10, vmul=0.8)
# (calibrated against Generic Wood 8's knob at value 0.5: face L 22 with fine pale fibres along
# the pointer (local std 2.8), a dark bevel, the carved V notch L 25)
WOOD_T = None


def wood_h(a):
    W = WOOD
    def hf(x, y):
        r = np.hypot(x, y); u, w = along(x, y, a)
        body = cyl(r, W['rad'], 13.0, W['edge'], 0.6)
        vw = W['vw'] * np.clip((u - 3.0) / 21.0, 0, 1)
        groove = np.where((u > 3.0) & (u < 26.0) & (np.abs(w) < vw), -W['depth'] * (1 - np.abs(w) / np.maximum(vw, 1e-3)), 0)
        return (body + groove).astype(f32)
    return hf


def wood_m(a):
    W = WOOD
    def m(x, y, z):
        global WOOD_T
        if WOOD_T is None:
            from numpy.fft import fft2, ifft2, fftfreq
            n = 1024; rng = np.random.default_rng(31)
            F = fft2(rng.normal(0, 1, (n, n))); fy = fftfreq(n)[:, None]; fx = fftfreq(n)[None, :]
            WOOD_T = np.real(ifft2(F * np.exp(-2 * np.pi ** 2 * ((fx * W['across']) ** 2 + (fy * W['along']) ** 2)))).astype(f32)
            WOOD_T /= WOOD_T.std()
        r = np.hypot(x, y); u, w = along(x, y, a)
        g = WOOD_T[((u + 40) * 16).astype(int) % 1024, ((w + 40) * 16).astype(int) % 1024]
        streak = np.clip(g - W['thr'], 0, None) ** 1.5 * W['gain']
        base = np.array((W['base'],) * 3, f32)[None, None, :] + np.array((W['streak'], W['streak'] * 0.97, W['streak'] * 0.94), f32) * streak[..., None]
        ptr = (u > 3.0) & (u < 25.0) & (np.abs(w) < W['vw'] * np.clip((u - 3.0) / 21.0, 0, 1) * 0.8)
        ridge = (u > 6.0) & (u < 25.0) & (np.abs(w) < 0.35)
        alb = np.where(ridge[..., None], np.array((W['ridge'],) * 3, f32), np.where(ptr[..., None], np.array((W['notch'],) * 3, f32), base))
        return dict(metal=False, albedo=alb, spec=np.where(ptr, 0.05, W['spec'])[..., None], f0=0.04, rr=W['rough'], rt=W['rough'],
                    mul=np.where(ptr & ~ridge, W['vmul'], 1.0 - 0.4 * np.clip((r - 24.3) / 1.2, 0, 1)))
    return m


# ---- the lacquer panels' black knob (Aux / General Audio): the big ridged knob, darker and
# flatter as Logic's (sampled: median grey 32, grooves 18, almost no sheen)
def big2_m(a, R=26.0):
    # (calibrated against General Audio 8's knob at value 0.5: flanks L 8.5, bar 25, line p95 73)
    def m(x, y, z):
        w = x * np.cos(a) + y * np.sin(a); r = np.hypot(x, y)
        bar = (np.abs(w) < 0.36 * R) & (r < R - 1.6)
        gr = (np.abs(np.abs(w) - 0.36 * R) < 1.2) & (r < R - 1.6)
        # the white pointer line on the bar, from the rim to near the centre, as Logic's
        u, v = along(x, y, a)
        line = (u > 8.0) & (u < R - 1.0) & (np.abs(v) < 0.75)
        alb = np.where(line[..., None], np.array((0.36, 0.36, 0.36), f32), np.where(bar[..., None], np.array((0.008, 0.008, 0.009), f32), np.array((0.003, 0.003, 0.0035), f32)))
        return dict(metal=False, albedo=alb, spec=np.where(line, 0.3, 0.05)[..., None], f0=0.03, rr=0.16, rt=0.16, mul=np.where(gr, 0.30, 1.0))
    return m


# ---- Modern Black: a matte grey disc r 20 in a dark gap, a grey ring r 24.5-28 over the travel,
# a white pointer line; Modern Synth: a light grey dome r 13.5 in a black ring to r 20.5 with a
# dark pointer bar and grey dots at the travel's ends
def mb_h(a):
    def hf(x, y):
        r = np.hypot(x, y); th = np.arctan2(x, -y)
        ring = np.where((r > 24.5) & (r < 28.0) & (np.abs(th) < np.radians(150)), 0.8, 0)
        disc = cyl(r, 20.0, 5.0, 1.2, 0.4)
        return np.maximum(ring, disc).astype(f32)
    return hf


def mb_m(a):
    def m(x, y, z):
        r = np.hypot(x, y); u, w = along(x, y, a)
        ptr = (u > 7.0) & (u < 19.0) & (np.abs(w) < 0.8) & (z > 4.0)
        alb = np.where(ptr[..., None], np.array((0.80, 0.80, 0.80), f32), np.where((r < 20.5)[..., None], np.array((0.105, 0.105, 0.105), f32), np.array((0.045, 0.045, 0.045), f32)))
        return dict(metal=False, albedo=alb, spec=0.25, f0=0.04, rr=0.20, rt=0.20)
    return m


def ms_h(a):
    def hf(x, y):
        r = np.hypot(x, y); u, w = along(x, y, a)
        surround = np.where(r < 25.0, 0.4, 0)
        ring = cyl(r, 20.5, 2.4, 0.8, 0.4)
        dome = np.where(r < 13.6, 6.0 + 2.2 * np.sqrt(np.clip(1 - (r / 13.6) ** 2, 0, 1)), 0)
        bar = np.where((u > 4.0) & (u < 13.0) & (np.abs(w) < 1.4) & (r < 13.4), 0.5, 0)
        dots = np.zeros_like(r)
        for e in (-150.0, 150.0):
            ex, ey = 23.0 * np.sin(np.radians(e)), -23.0 * np.cos(np.radians(e))
            dd = (x - ex) ** 2 + (y - ey) ** 2
            dots = np.maximum(dots, np.where(dd < 1.3 ** 2, 0.4 + 0.5 * np.sqrt(np.clip(1 - dd / 1.69, 0, 1)), 0))
        return np.maximum.reduce([surround, ring, dome + bar, dots]).astype(f32)
    return hf


def ms_m(a):
    def m(x, y, z):
        r = np.hypot(x, y); u, w = along(x, y, a)
        dome = r < 13.6
        bar = (u > 4.0) & (u < 13.0) & (np.abs(w) < 1.4) & (r < 13.4)
        dot = (r > 21.5) & (r < 24.5) & (z > 0.45)
        alb = np.where(bar[..., None], np.array((0.17, 0.17, 0.17), f32),
              np.where(dome[..., None], np.array((0.36, 0.36, 0.36), f32),
              np.where(dot[..., None], np.array((0.45, 0.45, 0.45), f32),
              np.where((r < 20.5)[..., None], np.array((0.006, 0.006, 0.006), f32), np.array((0.040, 0.040, 0.040), f32)))))
        return dict(metal=False, albedo=alb, spec=np.where(dome, 0.35, 0.2)[..., None], f0=0.04, rr=np.where(dome, 0.10, 0.2), rt=np.where(dome, 0.10, 0.2))
    return m


# ---- the panel lamp: a small domed jewel (r 7.3 as measured on the ChromaVerb panel), faceted
# lens over a lit filament glow when on, a thin dark bezel
def jewel_h(x, y):
    r = np.hypot(x, y)
    bez = cyl(r, 7.4, 0.8, 0.3, 0.2)
    dome = np.where(r < 7.1, 1.0 + 3.2 * np.sqrt(np.clip(1 - (r / 7.1) ** 2, 0, 1)), 0)
    return np.maximum(bez, dome).astype(f32)


LAMP = dict(g=0.21, k=0.92, emis=0.5, alb=0.6, base=0.45, core=0.9, edgek=0.3, sky=0.03, f0=0.04, rough=0.012, spec=1.4, cw=8.0, bloom=0.35, bloomr=2.5)
# (v4, calibrated on the ChromaVerb panel's lit lamp: a glossy dome, a deeper orange-red at the edge
# (more glass), the glow brightest a little below the centre, a crisp key-light spot, a soft glow onto
# the panel; no ambient sheen on the lens)


def jewel_m(c, on):
    L_ = LAMP
    c = np.array((c[0], L_['g'] if c[0] > 0.95 else c[1], c[2]), f32)
    def m(x, y, z):
        r = np.hypot(x, y); lens = (r < 7.1)[..., None]
        core = np.exp(-((x + 0.3) ** 2 + (y - 0.9) ** 2) / L_['cw'])[..., None]
        edge = np.clip(r / 7.1, 0, 1)[..., None] ** 2
        deep = np.array((1.0, L_['g'] * 0.55, 0.0), f32)
        glow = ((L_['base'] + L_['core'] * core) * c * (1 - edge) + edge * deep * L_['edgek']) * (1.0 if on else 0.0)
        return dict(sky=np.where(r < 7.1, L_['sky'], 1.0), metal=False, albedo=np.where(lens, c * (L_['alb'] if on else 0.07), np.array((0.02, 0.01, 0.01), f32)),
                    f0=np.where(r < 7.1, L_['f0'], 0.04), rr=L_['rough'], rt=L_['rough'], spec=L_['spec'], emis=np.where(lens, glow * L_['emis'], 0))
    return m


def lamp_glow(name):
    """The lit lamp's soft glow onto the panel, laid under the render (r 6.8 + a 2.5 pt falloff)."""
    im = np.asarray(Image.open(name + '.png').convert('RGBA'), f32) / 255
    n = im.shape[0]; cc = (n - 1) / 2
    yy, xx = np.mgrid[0:n, 0:n].astype(f32); r = np.hypot(xx - cc, yy - cc) / 2
    b = LAMP['bloom'] * np.exp(-(np.clip(r - 6.8, 0, None) / LAMP['bloomr']) ** 2)
    a0 = im[..., 3:4]; col = np.array((1.0, 0.45, 0.05), f32); a = a0 + b[..., None] * (1 - a0)
    rgb = (im[..., :3] * a0 + col * b[..., None] * (1 - a0)) / np.maximum(a, 1e-4)
    Image.fromarray((np.dstack([rgb, a]).clip(0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA').save(name + '.png')


# ---- v4 lamp (2026-11-24, the user: "the lamp still looks really bad"): shaded directly as a glass
# dome lit from inside, fitted pixel by pixel to the ChromaVerb panel's lit lamp (r 6.8 pt at the
# panel's 0.92: a broad window reflection across the top (near white, fading to yellow), the body
# orange (255,166,48) deepening towards the bottom (232,103,3) and the sides, a thin dark glass rim,
# a contact shadow under it and a faint glow onto the panel). 2 px per point, 4x4 supersampled.
JEWEL_PAL = {
    'amber': dict(mid=(255, 172, 52), bot=(236, 112, 8), white=(255, 253, 225), halo=(255, 222, 125), rim=(118, 42, 14), glow=(1.0, 0.45, 0.05)),
    'red': dict(mid=(240, 52, 38), bot=(196, 18, 14), white=(255, 236, 228), halo=(255, 150, 130), rim=(90, 10, 10), glow=(1.0, 0.12, 0.08)),
}


def jewel_v4(name, pal, on, R=7.39, hw=13.0, S2=2, ss=4):
    P = {k: np.array(v, f32) / (255 if k != 'glow' else 1) for k, v in JEWEL_PAL[pal].items()}
    n = int(2 * hw * S2) * ss; c = n / 2
    yy, xx = np.mgrid[0:n, 0:n].astype(f32)
    x = (xx + 0.5 - c) / (S2 * ss); y = (yy + 0.5 - c) / (S2 * ss)
    u, v = x / R, y / R; rho = np.hypot(u, v)
    t = np.clip((v + 0.3) / 1.0, 0, 1)[..., None]
    body = P['mid'] * (1 - t) + P['bot'] * t
    f = np.clip(rho, 0, 1)[..., None] ** 2
    body = body * (1 - f * np.array((0.16, 0.42, 0.80), f32))
    core = np.exp(-((u / 0.42) ** 2 + ((v - 0.05) / 0.42) ** 2))[..., None] * 0.22   # (the light inside, seen through the dome)
    w1 = np.exp(-((u / 0.48) ** 4 + ((v + 0.80) / 0.20) ** 2))[..., None]
    w2 = np.exp(-((u / 0.62) ** 2 + ((v + 0.52) / 0.24) ** 2))[..., None] * 0.85
    lift = np.exp(-((u / 0.35) ** 2 + ((v - 0.66) / 0.10) ** 2))[..., None] * 0.18
    if not on:
        body = body * 0.22; w1 = w1 * 0.55; w2 = w2 * 0.15; lift = lift * 0; core = core * 0
    col = body + (P['halo'] - body) * w2
    col = col + (P['white'] - col) * w1 + (lift + core) * (1 - col)
    rim = np.clip((rho - 0.935) / 0.06, 0, 1)[..., None] * (1 - 0.7 * w1)
    col = col * (1 - rim) + P['rim'] * (0.45 if not on else 1.0) * rim
    inside = np.clip((1.0 - rho) * R * S2 + 0.5, 0, 1)
    d = np.clip(np.hypot(x, y - 0.5) - R, 0, None)
    shadow = 0.45 * np.exp(-(d / 0.7) ** 2)
    glow = (0.10 if on else 0.0) * np.exp(-(np.clip(np.hypot(x, y) - R, 0, None) / 2.5) ** 2)
    a_out = np.clip(shadow + glow, 0, 1)
    out_rgb = (P['glow'] * glow[..., None]) / np.maximum(a_out, 1e-4)[..., None]
    a = inside + a_out * (1 - inside)
    rgb = (col * inside[..., None] + out_rgb * (a_out * (1 - inside))[..., None]) / np.maximum(a, 1e-4)[..., None]
    im = np.dstack([np.clip(rgb, 0, 1), np.clip(a, 0, 1)])
    m = n // ss
    im = (im * np.dstack([np.ones_like(a)] * 3 + [np.ones_like(a)]))
    pm = np.dstack([im[..., :3] * im[..., 3:], im[..., 3:]]).reshape(m, ss, m, ss, 4).mean((1, 3))
    rgb = pm[..., :3] / np.maximum(pm[..., 3:], 1e-6)
    Image.fromarray((np.dstack([rgb, pm[..., 3:]]).clip(0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA').save(name + '.png')


def tog2_h(up, R=15.6):
    """Logic's panel toggle seen from above (ChromaVerb panel, measured: nut 34 pt across): a hex
    nut, a concave chrome collar round a wide black hole (r 7.5), the lever rising out of the hole
    and leaning up (on) or down (off) past the nut's edge, a rounded tip."""
    def hf(x, y):
        r = np.hypot(x, y); d = rp.hexd(x / R, y / R) * R
        top = np.minimum(4.2, np.minimum(4.2 - np.clip(r - 0.9 * R, 0, None) * 0.85, 4.2 - np.clip(d + 0.5, 0, None) * 1.3))
        nut = np.where(r > 10.0, top * np.clip(1 - d / 0.3, 0, 1), 0)
        collar = np.where((r > 7.5) & (r < 11.0), 4.6 + 1.6 * np.sin(np.pi * (r - 7.5) / 3.5), 0)
        hole = np.where(r <= 7.5, 0.6, 0)
        s_ = -1.0 if up else 1.0; lev = np.zeros_like(r)
        for t in np.linspace(0, 1, 24):
            # (v6: Logic's lever is short and bent outward, its tip a rounded ball: the path curves away from the
            # nut's centre as it rises and the last part leans over; ball r 4.6 at the end)
            cy = s_ * (2.0 * t + 5.5 * t * t); cz = 1.0 + 9.0 * t - 2.0 * t * t; rad = 3.6 + 0.5 * t + 0.5 * max(0.0, t - 0.85) / 0.15; dd = x * x + (y - cy) ** 2
            lev = np.maximum(lev, np.where(dd < rad * rad, cz + np.sqrt(np.clip(rad * rad - dd, 0, None)), 0))
        return np.maximum.reduce([nut, collar, hole, lev]).astype(f32)
    return hf


def tog2_m(x, y, z):
    """Nickel nut, collar and lever (calibrated on the ChromaVerb panel: nut L 42), the hole black."""
    r = np.hypot(x, y); hole = (r <= 7.5) & (z < 1.0)
    return dict(metal=~hole, albedo=np.broadcast_to(np.array((0.005, 0.005, 0.005), f32), x.shape + (3,)), f0=np.where(hole, 0.0, 1.0), spec=np.where(hole, 0.0, 0.2)[..., None],
                rr=0.06, rt=0.06, tint=(TOG_TINT,) * 3)


# ---- v5 knobs measured from their layouts' captures (Logic 13, @2x; radii in points)
# Vintage Clav: an ivory dome r 28.8 with a rounded edge and a grey dimple r 3.2 at r 16.5 for the pointer
def clav_h(a):
    def hf(x, y):
        r = np.hypot(x, y); u, w = along(x, y, a)
        body = cyl(r, 28.8, 9.0, 3.2, 0.5) + np.where(r < 25.6, 0.8 * (1 - (r / 25.6) ** 2), 0)
        dd = (u - 16.5) ** 2 + w ** 2
        return (body - np.where(dd < 3.2 ** 2, 0.9 * np.sqrt(np.clip(1 - dd / 3.2 ** 2, 0, 1)), 0)).astype(f32)
    return hf


def clav_m(a):
    def m(x, y, z):
        u, w = along(x, y, a); dim = (u - 16.5) ** 2 + w ** 2 < 3.2 ** 2
        alb = np.where(dim[..., None], np.array((0.30, 0.32, 0.29), f32), np.array((0.70, 0.70, 0.64), f32))
        return dict(metal=False, albedo=alb, f0=0.04, spec=0.35, rr=0.10, rt=0.10)
    return m


# Electronic Drums: a dark grey disc r 25.6, lightly brushed, with a rounded edge; an orange pointer bar r 12.5-25
def ed_h(a):
    def hf(x, y):
        r = np.hypot(x, y)
        return cyl(r, 25.6, 6.0, 1.8, 0.5).astype(f32)
    return hf


def ed_m(a):
    def m(x, y, z):
        u, w = along(x, y, a); r = np.hypot(x, y)
        ptr = (u > 12.5) & (u < 25.0) & (np.abs(w) < 0.9)
        br = 1 + 0.05 * fine_noise(5, 512, 0.6)[((y + 40) * 6).astype(int) % 512, ((x + 40) * 0.6).astype(int) % 512]
        alb = np.where(ptr[..., None], np.array((0.75, 0.32, 0.05), f32), np.array((0.060, 0.060, 0.062), f32))
        return dict(metal=False, albedo=alb, f0=0.04, spec=0.25, rr=0.18, rt=0.18, mul=np.where(ptr, 1.0, br))
    return m


# Mellotron: a black eight-lobed skirt r 28 (lobes 1.6 deep) round a spun chrome cap r 17 on a dark collar r 19,
# two small white pointer dots on the skirt's shoulder at r 23.5
def mel_h(a):
    def hf(x, y):
        r = np.hypot(x, y); th = np.arctan2(y, x) - a
        rl = r * 26.4 / (26.4 + 1.1 * np.cos(8 * th))
        skirt = cyl(rl, 26.4, 7.0, 2.6, 0.5)
        collar = cyl(r, 19.0, 9.0, 0.8, 0.3)
        cap = np.where(r < 17.0, 10.0 + 0.4 * (1 - (r / 17.0) ** 2), 0)
        return np.maximum.reduce([skirt, collar, cap]).astype(f32)
    return hf


def mel_m(a):
    def m(x, y, z):
        r = np.hypot(x, y); u, w = along(x, y, a)
        cap = (r < 17.0) & (z > 9.5)
        dot = ((u - 23.0) ** 2 + (w - 1.2) ** 2 < 0.9 ** 2) | ((u - 21.0) ** 2 + (w - 2.6) ** 2 < 0.7 ** 2)
        th = np.arctan2(x, -y)
        alb = np.where(dot[..., None], np.array((0.85, 0.85, 0.85), f32), np.array((0.006, 0.006, 0.006), f32))
        return dict(metal=cap, albedo=alb, tint=(0.55,) * 3, f0=0.04, spec=np.where(dot, 0.3, 0.3)[..., None],
                    mul=np.where(cap, 1 + 0.35 * np.cos(2 * th) + 0.15 * np.sin(r * 2 * np.pi / 1.0), 1.0),
                    rr=np.where(cap, 0.25, 0.12), rt=np.where(cap, 0.01, 0.12))
    return m


# British Combo (amps): a black chicken-head knob (measured on the British Combo capture: body r 18 at the
# knob's centre, a tapered fin from its wide tail r 24 below the centre to its tip r 28 along the pointer, a
# white line inlay along the fin's ridge); the scale's numbers are printed on the panel (scpanel amp_knob)
def chk_h(a):
    def hf(x, y):
        x, y = x / 1.22, y / 1.22   # (v6: scaled to the capture's size)
        r = np.hypot(x, y); u, w = along(x, y, a)
        body = cyl(r, 18.0, 7.0, 5.0, 0.5)
        t = np.clip((u + 24.0) / 52.0, 0, 1); half = 7.5 - 5.8 * t
        inside = (u > -24.0) & (u < 28.0) & (np.abs(w) < half)
        ridge = (12.5 - 3.0 * t) * np.sqrt(np.clip(1 - (w / np.maximum(half, 0.1)) ** 2, 0, 1)) * np.clip((28.0 - u) / 2.5, 0, 1) * np.clip((u + 24.0) / 2.5, 0, 1)
        fin = np.where(inside, ridge, 0)
        return np.maximum(body, fin).astype(f32)
    return hf


def chk_m(a):
    def m(x, y, z):
        x, y = x / 1.22, y / 1.22   # (v6: scaled to the capture's size)
        u, w = along(x, y, a)
        line = (u > 3.0) & (u < 22.0) & (np.abs(w) < 0.6) & (z > 8.0)
        alb = np.where(line[..., None], np.array((0.8, 0.8, 0.78), f32), np.array((0.003, 0.003, 0.003), f32))
        return dict(metal=False, albedo=alb, f0=0.04, spec=0.35, rr=0.07, rt=0.07)
    return m


# Classic Bass Amp: a spun chrome cap r 18.5 with a black pointer line (r 5-14), a black knurled ring to r 22
# (40 teeth), a blue skirt r 22-26.5 with 11 triangular points to r 30.5 at the scale's steps (measured:
# blue extents r 34 across x incl. the side points, knob centre on the black body)
def cba_h(a):
    def hf(x, y):
        x, y = x / 1.08, y / 1.08   # (v6: scaled to the capture's size)
        r = np.hypot(x, y); th = np.arctan2(x, -y)
        k = np.clip((np.radians(150) - np.abs(th)) / np.radians(300), -1, 1)
        step = np.radians(30.0); ph = np.abs(((th + np.radians(150)) % step) - step / 2) / (step / 2)
        pts = np.where(np.abs(th) <= np.radians(152), 26.5 + 4.0 * np.clip(ph * 0 + (1 - (1 - ph)), 0, 1) * 0, 26.5)
        tip = 26.5 + 4.5 * np.clip(1 - ph * 2.2, 0, 1)
        skirt = np.where(r < np.where(np.abs(th) <= np.radians(152), tip, 26.5), 2.0, 0)
        knurl = cyl(r * 25.0 / (25.0 + 0.4 * np.cos(48 * np.arctan2(y, x))), 25.0, 6.5, 1.2, 0.3)
        cap = np.where(r < 18.0, 7.0 + 0.6 * (1 - (r / 18.0) ** 2), 0)
        return np.maximum.reduce([skirt, knurl, cap]).astype(f32)
    return hf


def cba_m(a):
    def m(x, y, z):
        x, y = x / 1.08, y / 1.08   # (v6: scaled to the capture's size)
        r = np.hypot(x, y); u, w = along(x, y, a); th = np.arctan2(x, -y)
        cap = (r < 18.0) & (z > 6.9)
        line = cap & (u > 5.0) & (u < 14.0) & (np.abs(w) < 0.9)
        blue = (z < 2.5) & (r >= 24.5)
        alb = np.where(blue[..., None], np.array((0.06, 0.28, 0.62), f32), np.array((0.01, 0.01, 0.01), f32))
        return dict(metal=cap & ~line, albedo=alb, tint=(0.72,) * 3, f0=0.05, spec=np.where(blue, 0.35, 0.4)[..., None],
                    mul=np.where(cap, (1 + 0.25 * np.cos(2 * th)) * (1 + 0.06 * np.sin(r * 2 * np.pi / 0.6)), 1.0),
                    rr=np.where(cap, 0.22, 0.1), rt=np.where(cap, 0.01, 0.1))
    return m


# Modern Synth 2 Tab: a dark grey disc r 25 with a soft edge, a white pointer line r 18-25, in a light grey ring
# r 28.5-31 over the travel
def mst_h(a):
    def hf(x, y):
        r = np.hypot(x, y); th = np.arctan2(x, -y)
        ring = np.where((r > 28.5) & (r < 31.0) & (np.abs(th) < np.radians(150)), 0.15, 0)
        return np.maximum(ring, cyl(r, 25.0, 6.0, 2.5, 0.5)).astype(f32)
    return hf


def mst_m(a):
    def m(x, y, z):
        u, w = along(x, y, a); r = np.hypot(x, y)
        ptr = (u > 17.0) & (u < 24.5) & (np.abs(w) < 0.7)
        alb = np.where(ptr[..., None], np.array((0.85, 0.85, 0.85), f32), np.where((r > 27.0)[..., None], np.array((0.40, 0.40, 0.40), f32), np.array((0.075, 0.075, 0.075), f32)))
        return dict(metal=False, albedo=alb, f0=0.04, spec=0.2, rr=0.2, rt=0.2)
    return m


TOG_TINT = 0.45


# (name: height fn, material fn, half box in points padded for the whole cast shadow, max height,
# unit, shadow strength calibrated against the capture)
V2_KNOBS = {
    'gold2': (gold_h, gold_m, 42.0, 11.5, 30.2, 1.0),
    'ep2': (ep_h, ep_m, 50.0, 16.5, 34.5, 0.4),
    'wood2': (wood_h, wood_m, 40.0, 14.0, 25.5, 0.3),
    'big2': (big_h, big2_m, 40.0, 14.0, 26.0, 0.22),
    'mb2': (mb_h, mb_m, 35.0, 6.5, 20.0, 0.5),
    'ms2': (ms_h, ms_m, 34.0, 9.0, 13.6, 0.5),
    'b3k2': (b3_h, b3_m, 32.0, 10.5, 23.0, 0.5),
    'clav2': (clav_h, clav_m, 38.0, 10.5, 28.8, 0.5),
    'ed2': (ed_h, ed_m, 34.0, 7.0, 25.6, 0.4),
    'mel2': (mel_h, mel_m, 36.0, 11.0, 26.4, 0.5),
    'mst2': (mst_h, mst_m, 37.0, 7.0, 25.0, 0.3),
    'chk2': (chk_h, chk_m, 42.0, 13.0, 22.0, 0.6),
    'cba2': (cba_h, cba_m, 40.0, 8.0, 19.4, 0.5),
}


def v2_jobs():
    J = []
    for nm, (h, mm, half, zm, unit, sh) in V2_KNOBS.items():
        n = NF2
        for i in range(n):
            a = turn(i)
            J.append((f'_{nm}_{i}', h(a), half, half, zm, mm(a), unit, {'shadow': sh}))
    for nm, col in (('amber', (1.0, 0.15, 0.0)), ('red', (0.9, 0.05, 0.04))):
        J.append((f'jewel_{nm}_on', jewel_h, 13.0, 13.0, 5.0, jewel_m(col, True), 7.1, {'shadow': 0.5}))
        J.append((f'jewel_{nm}_off', jewel_h, 13.0, 13.0, 5.0, jewel_m(col, False), 7.1, {'shadow': 0.5}))
    J.append(('tog2_up', tog2_h(True), 34.0, 36.0, 16.0, tog2_m, 15.6, {'shadow': 0.6}))
    J.append(('tog2_down', tog2_h(False), 34.0, 36.0, 16.0, tog2_m, 15.6, {'shadow': 0.6}))
    return J


V2 = v2_jobs()


def run_v2(j):
    nm, hf, hw, hh, zm, mat, unit, kw = V2[j]
    if not os.path.exists(nm + '.png'):
        rp.render(hf, hw, hh, zm, mat, nm + '.png', unit, S=S2X, ss=SS2X, **kw)
        soft = SOFT.get(nm.lstrip('_').rsplit('_', 1)[0])
        if soft:   # (the capture's own softness at 2 px per point: fine detail within 15 % of Logic's)
            from PIL import ImageFilter
            Image.open(nm + '.png').filter(ImageFilter.GaussianBlur(soft)).save(nm + '.png')
    return nm


SOFT = {'gold2': 0.9, 'b3k2': 0.5}


# ---- v2 panel surfaces: signed grain at 4 px per point, 3072 x 1024 px (768 x 256 pt: no repeat
# across a 730-point panel), the deviation in grey levels and its streak lengths as sampled from
# the captures (EP plate: sd 2.1, streaks ~3 pt along, < 0.25 pt across; wood: sd 4.2, ~30 pt
# along, < 0.25 pt across; lacquer: sd 0.8, ~0.5 pt). Stored as LA: L = sign, A = |dev| / the
# headroom at the material's grey (so drawing it at full strength adds exactly the deviation).
def grain_v2(name, sd, sx, sy, base, seed):
    w, h = 3072, 1024
    rng = np.random.default_rng(seed)
    a = rng.normal(0, 1, (h, w)).astype(f32)
    from numpy.fft import fft2, ifft2, fftfreq
    fy = fftfreq(h)[:, None]; fx = fftfreq(w)[None, :]
    g = np.exp(-2 * (np.pi ** 2) * ((fx * sx) ** 2 + (fy * sy) ** 2))
    a = np.real(ifft2(fft2(a) * g)).astype(f32)
    a = a / a.std() * sd
    al = np.where(a > 0, a / (255.0 - base), -a / base)
    L = np.where(a > 0, 255, 0).astype(np.uint8)
    Image.fromarray(np.dstack([L, (np.clip(al, 0, 1) * 255 + 0.5).astype(np.uint8)]), 'LA').save(f'tex2_{name}.png', optimize=True)


def textures_v2():
    grain_v2('brushed', 2.1, 12.0, 0.35, 205.0, 41)     # (EP plates and ribs: px at 4 px/pt)
    grain_v2('wood', 4.2, 120.0, 0.35, 108.0, 42)
    grain_v2('lacquer', 0.8, 2.0, 1.6, 100.0, 43)


LEDS = (('amber', (1.0, 0.24, 0.0)), ('red', (0.85, 0.03, 0.05)), ('green', (0.05, 0.75, 0.10)), ('blue', (0.05, 0.40, 0.95)))


def lights():
    glow_sprite('xy_puck', 22.0, 8.0, (0.28, 0.80, 0.96), 5.0, 0.30)
    for nm, c in LEDS:
        bloom_under(f'led_{nm}_on', tuple(min(1.0, v * 1.15 + 0.1) for v in c), 3.2, 0.42)


def jobs():
    J = []
    for i in range(NF):
        a = np.pi * i / NF
        J.append((f'_big_{i}', big_h(a), 36, 36, 14, big_m(a), 26, {}))
    J += [('small', small_h, 28, 28, 12, small_m, 19, {}),
          ('tog_up', rp.toggle_h(True), 22, 26, 23, rp.toggle_m, 15.6, {}), ('tog_down', rp.toggle_h(False), 22, 26, 23, rp.toggle_m, 15.6, {}),
          ('btn_up', rp.button_h(0), 18, 18, 6, rp.button_m, 12.4, {}), ('btn_down', rp.button_h(1.6), 18, 18, 6, rp.button_m, 12.4, {}),
          ('fader', cap_h, 16, 22, 9, cap_m, 12, {}), ('xy_pad', pad_h, 54, 54, 4, pad_m, 30, dict(cast=(0.6, 1.2, 1.5))),
          ('tab_brown', tab_h, 14, 16, 8, tab_m((0.20, 0.08, 0.035)), 10, {}), ('tab_white', tab_h, 14, 16, 8, tab_m((0.82, 0.80, 0.74)), 10, {}),
          ('tab_black', tab_h, 14, 16, 8, tab_m((0.018, 0.018, 0.02)), 10, {})]
    for nm, c in LEDS:
        J += [(f'led_{nm}_on', led_h, 12, 12, 7, led_m(c, True), 9.4, {}), (f'led_{nm}_off', led_h, 12, 12, 7, led_m(c, False), 9.4, {})]
    return J


JOBS = jobs()


def run_job(j):
    nm, hf, hw, hh, zm, mat, unit, kw = JOBS[j]
    rp.render(hf, hw, hh, zm, mat, nm + '.png', unit, S=S, ss=SS, **kw)
    return nm


# ---- tileable surface textures (grey, as light/dark alpha over the panel colour)
def tile(seed, n=256):
    rng = np.random.default_rng(seed)
    return rng.normal(0, 1, (n, n)).astype(f32)


def wrap_blur(a, sx, sy):
    from numpy.fft import fft2, ifft2, fftfreq
    n = a.shape[0]; fy = fftfreq(n)[:, None]; fx = fftfreq(n)[None, :]
    g = np.exp(-2 * (np.pi ** 2) * ((fx * sx) ** 2 + (fy * sy) ** 2))
    return np.real(ifft2(fft2(a) * g)).astype(f32)


def norm(a):
    a = a - a.mean(); return a / (np.abs(a).max() + 1e-6)


def textures():
    """Calm, large-scale surface detail only: nothing finer than ~2 px at 1x (4 px here at 2x),
    so it can't alias into speckle; 512 px tiles (256 points) so repeats aren't seen."""
    T = {}
    n = 512
    T['grain'] = norm(wrap_blur(tile(1, n), 4, 4) * 0.5 + wrap_blur(tile(2, n), 24, 24) * 4)            # lacquer: soft flake, slow clouds
    T['brushed'] = norm(wrap_blur(tile(3, n), 80, 3.0) + 0.4 * wrap_blur(tile(4, n), 30, 30) * 4)         # aluminium: long soft strokes
    t = wrap_blur(tile(5, n), 5, 5); T['tolex'] = norm(np.tanh(t * 6) * 0.6 + wrap_blur(tile(6, n), 30, 30) * 3)  # soft pebbled vinyl
    g = wrap_blur(tile(7, n), 120, 4); T['wood'] = norm(np.sin(g * 60) * 0.5 + wrap_blur(tile(8, n), 60, 4) * 3)  # long grain
    T['matte'] = norm(wrap_blur(tile(9, n), 28, 28))                                                      # satin: large-scale only
    for k, a in T.items():
        al = np.clip(np.abs(a), 0, 1)
        rgb = np.where(a[..., None] > 0, 255, 0).repeat(3, -1)
        im = np.dstack([rgb, (al * 255)]).astype(np.uint8)
        Image.fromarray(im, 'RGBA').save(f'tex_{k}.png')
    return list(T)


def strip(name, n):
    ims = [Image.open(f'_{name}_{i}.png') for i in range(n)]; w, h = ims[0].size
    out = Image.new('RGBA', (w * n, h)); [out.paste(im, (i * w, 0)) for i, im in enumerate(ims)]; out.save(name + '.png')
    for i in range(n):
        os.remove(f'_{name}_{i}.png')


def pack(work, assets):
    for d in ('1x', '2x'):
        os.makedirs(os.path.join(assets, d), exist_ok=True)
    names = ['big', 'xy_puck'] + [j[0] for j in JOBS if j[0][0] != '_'] + [f'tex_{k}' for k in ('grain', 'brushed', 'tolex', 'wood', 'matte')]
    for n in names:
        im = Image.open(os.path.join(work, n + '.png'))
        im.save(os.path.join(assets, '2x', n + '.png'), optimize=True)
        if n.startswith('tex_'):
            half = im.resize((im.width // 2, im.height // 2), Image.LANCZOS)    # (tiles: the same pattern at 1 px per point)
        else:
            half = im.resize((im.width // 2, im.height // 2), Image.LANCZOS)
        half.save(os.path.join(assets, '1x', n + '.png'), optimize=True)
    print('packed', len(names))


if __name__ == '__main__':
    work = os.path.abspath(sys.argv[1]); os.makedirs(work, exist_ok=True); os.chdir(work)
    if len(sys.argv) > 2 and sys.argv[2] == 'v2':
        # python3 render_sc.py <work> v2 [names…]: the v2 parts (strips of 64 frames) and grain
        import multiprocessing as mp
        only = sys.argv[3:]
        todo = [j for j in range(len(V2)) if not V2[j][0].startswith('jewel') and (not only or any(V2[j][0].lstrip('_').startswith(o) for o in only))]
        with mp.get_context('fork').Pool(2) as p:
            for nm in p.imap_unordered(run_v2, todo):
                print(nm, flush=True)
        for nm in V2_KNOBS:
            if all(os.path.exists(f'_{nm}_{i}.png') for i in range(64)):
                strip(nm, 64)
        if not only or any(o.startswith('jewel') for o in only):
            for pal in JEWEL_PAL:
                for on in (True, False):
                    jewel_v4(f'jewel_{pal}_{"on" if on else "off"}', pal, on)
        if not only or 'tex' in only:
            textures_v2()
        sys.exit()
    if len(sys.argv) > 2 and sys.argv[2] == 'pack':
        pack(work, os.path.abspath(os.path.join(HERE, '..', '..', sys.argv[3]) if not os.path.isabs(sys.argv[3]) else sys.argv[3]))
        sys.exit()
    import multiprocessing as mp
    only = sys.argv[2:]          # (names to redo: e.g. big led_)
    if not only:
        print('textures', textures())
    todo = [j for j in range(len(JOBS)) if not only or any(JOBS[j][0].lstrip('_').startswith(o) for o in only)]
    with mp.get_context('fork').Pool(2) as p:
        for nm in p.imap_unordered(run_job, todo):
            pass
    if not only or any('big'.startswith(o) or o.startswith('big') for o in only):
        strip('big', NF)
    if not only or any(o.startswith(('led', 'xy', 'light')) for o in only):
        lights()

    print('done')
