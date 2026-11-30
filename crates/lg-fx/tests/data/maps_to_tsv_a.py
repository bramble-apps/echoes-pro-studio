#!/usr/bin/env python3
"""Turn the verified plug-in maps (maps-R9 + verified-maps) for builder A's plug-ins into one TSV.
Lines: P<TAB>plugin<TAB>block_len<TAB>idx:val,idx:val...   (unmapped floats' defaults)
       T<TAB>plugin<TAB>idx<TAB>parameter<TAB>kind<TAB>start<TAB>nudged<TAB>shown   (tied rows)
       U<TAB>plugin<TAB>parameter<TAB>reason   (untied rows)"""
import re, sys, os
P = os.path.expanduser('~/research-private/plugins')
NAMES = ["Adaptive Limiter","Amp Designer","Auto Sampler","Auto-Funk","AutoFilter","BPM Counter","Bass Amp Designer","Beat Breaker","Bitcrusher","Blue Echo","Candy Fuzz","Channel EQ","Chorus","ChromaGlow","ChromaVerb","Classic Wah","Clip Distortion","Compressor","DeEsser 2","Delay Designer","Direction Mixer","Distortion","Distortion II","Double Dragon","Dr. Octave","EVOC 20 Filterbank","EVOC 20 TrackOscillator","Echo","EnVerb","Ensemble","Enveloper","Exciter","Expander","Flange Factory","Flanger","Fuzz Machine","Fuzz-Wah","Gain","Graphic EQ","Grinder","Grit","Happy Face Fuzz","Heavenly Chorus","Hi-Drive","I/O","Level Meter","Limiter","Linear Phase EQ","Loudness Meter","Match EQ","Microphaser","Modern Wah","Modulation Delay"]
def path(n):
    r9 = f'{P}/maps-R9/' + re.sub(r'[^A-Z0-9]+', '-', n.upper()).strip('-') + '-PARAM-MAP.txt'
    if os.path.exists(r9): return r9
    v = f'{P}/verified-maps/' + n.replace('/', '-') + '.txt'
    return v if os.path.exists(v) else None
num = r'[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?'
out = []
for n in NAMES:
    f = path(n)
    if not f:
        print('missing', n, file=sys.stderr); continue
    lines = open(f).read().splitlines()
    m = re.search(r'block has (\d+) floats', lines[0]); blen = int(m.group(1)) if m else 0
    sm = re.search(r"AuCU strings: \['[^']*', '([^']+)'", lines[1] if len(lines) > 1 else '')
    if sm:
        out.append(f'N\t{n}\t{sm.group(1)}')
    seen = set()
    for l in lines[3:]:
        if l.startswith('Unmapped floats'):
            out.append(f'P\t{n}\t{blen}\t' + ','.join(l.split(':', 1)[1].split()))
            continue
        mm = re.match(r'\s+(\d+)\s+(.+?)\s{2,}(.+?)\s+V (slider|toggle)(.*)$', l)
        if mm:
            idx, name, shown, kind, ev = int(mm.group(1)), mm.group(2), mm.group(3), mm.group(4), mm.group(5)
            if ev.startswith('(new value)') or idx in seen:
                out.append(f'U\t{n}\t{name}\tshares float {idx}'); continue
            if 'equal values' in ev:
                # (tied by order between verified neighbours: the start value only)
                v = re.match(rf'\s*({num})', shown.replace('+', ''))
                seen.add(idx)
                if v:
                    out.append(f'T\t{n}\t{idx}\t{name}\torder\t{v.group(1)}\t{v.group(1)}\t{shown}')
                else:
                    out.append(f'U\t{n}\t{name}\tresolved by order, no number')
                continue
            seen.add(idx)
            e = re.search(rf'({num})\s*->\s*({num})', ev)
            if not e:
                out.append(f'U\t{n}\t{name}\tno values in evidence'); continue
            out.append(f'T\t{n}\t{idx}\t{name}\t{kind}\t{e.group(1)}\t{e.group(2)}\t{shown}')
        elif l.strip():
            mu = re.match(r'\s+(.+?)\s{2,}(.+?)\s{2,}(.+)$', l)
            if mu: out.append(f'U\t{n}\t{mu.group(1)}\t{mu.group(3)[:90]}')
open(sys.argv[1], 'w').write('\n'.join(out) + '\n')
